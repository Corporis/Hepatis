//! The popup, laid out as Maccy's: a title and a search field, the pins,
//! the history, and the footer.

use std::borrow::Cow;
use std::ops::Range;

use gpui::{
    AssetSource, Bounds, ClickEvent, Context, Div, ElementInputHandler, EntityInputHandler,
    FocusHandle, FontStyle, FontWeight, HighlightStyle, InteractiveElement, IntoElement,
    KeyDownEvent, ModifiersChangedEvent, ParentElement, Pixels, Render, ScrollHandle, SharedString,
    Stateful, StatefulInteractiveElement, Styled, StyledText, Subscription, UTF16Selection,
    UnderlineStyle, Window, canvas, div, prelude::FluentBuilder, px, size, svg,
};
use hepatis_core::footer::Entry;
use hepatis_core::keys::{Key, Mods, row_shortcuts, visible_shortcut};
use hepatis_core::layout::{self, Chrome, Metrics};
use hepatis_core::settings::{HighlightMatch, PinTo, Settings};
use hepatis_core::{Effect, Target};

use crate::hotkey::{key_of, mods_of};
use crate::shell::{self, Shell};
use crate::theme::Theme;

const TITLE: &str = "Hepatis";
const PLACEHOLDER: &str = "type to search…";
const FONT_SIZE: f32 = 13.0;
const SEARCH_ICON: &str = "search.svg";
const SEPARATOR_HEIGHT: f64 = 1.0 + 2.0 * layout::SEPARATOR_PADDING;

/// The one drawing the popup needs: the magnifying glass.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        const GLASS: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round"><circle cx="6.7" cy="6.7" r="4.9"/><path d="M10.4 10.4 14.4 14.4"/></svg>"#;
        Ok((path == SEARCH_ICON).then(|| Cow::Borrowed(GLASS.as_bytes())))
    }

    fn list(&self, _path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(vec![SEARCH_ICON.into()])
    }
}

fn header_height(app: &hepatis_core::App) -> f64 {
    if app.search_visible() || app.settings.show_title {
        layout::VERTICAL_PADDING * 2.0 + layout::SEARCH_FIELD_HEIGHT
    } else {
        layout::VERTICAL_PADDING
    }
}

fn footer_height(app: &hepatis_core::App, metrics: Metrics) -> f64 {
    let entries = app.footer().len() as f64;
    if entries == 0.0 {
        return 0.0;
    }
    SEPARATOR_HEIGHT + entries * metrics.item_height + layout::VERTICAL_PADDING
}

/// How tall the popup wants to be for what it shows now.
pub fn height(app: &hepatis_core::App, metrics: Metrics) -> f64 {
    let (pinned, unpinned) = (app.history.pinned_rows().len(), app.history.unpinned_rows().len());
    let mut list = (pinned + unpinned) as f64 * metrics.item_height;
    if pinned > 0 && unpinned > 0 {
        list += SEPARATOR_HEIGHT;
    }
    let chrome = Chrome { header: header_height(app), footer: footer_height(app, metrics) };
    layout::popup_height(list, chrome, metrics, &app.settings, app.preview_open())
}

pub struct Popup {
    focus: FocusHandle,
    /// What the input method is still composing; not yet part of the search.
    marked: String,
    scroll: ScrollHandle,
    /// Where the search field is, for the input method's candidates.
    field: Option<Bounds<Pixels>>,
    /// The popup closes when it loses the keyboard, once it has had it.
    was_active: bool,
    _activation: Subscription,
}

impl Popup {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.was_active = true;
            } else if this.was_active && !cx.global::<Shell>().confirming {
                cx.defer(shell::close);
            }
        });
        Self {
            focus: cx.focus_handle(),
            marked: String::new(),
            scroll: ScrollHandle::new(),
            field: None,
            was_active: false,
            _activation: activation,
        }
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    /// Effects may close this window, so they wait until the event is over.
    fn later(effects: Vec<Effect>, cx: &mut Context<Self>) {
        if !effects.is_empty() {
            cx.defer(move |cx| shell::perform(effects, cx));
        }
        cx.notify();
    }

    fn query(cx: &Context<Self>) -> String {
        cx.global::<Shell>().app.history.query().to_string()
    }

    fn set_query(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        let effects = cx.global_mut::<Shell>().app.set_query(query);
        self.fit(window, cx);
        Self::later(effects, cx);
    }

    /// Makes the window as tall as its list, up to the size the user chose.
    pub fn fit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shell = cx.global::<Shell>();
        let wanted = px(height(&shell.app, shell.metrics) as f32);
        let now = window.bounds().size;
        if (now.height - wanted).abs() > px(0.5) {
            window.resize(size(now.width, wanted));
        }
    }

    pub fn scroll_to(&mut self, id: i64, cx: &mut Context<Self>) {
        let shell = cx.global::<Shell>();
        // The scrolled column holds the rows and, between pins and the
        // rest, one separator.
        let pin_to = shell.app.settings.pin_to;
        let (pinned, unpinned) =
            (shell.app.history.pinned_rows(), shell.app.history.unpinned_rows());
        let (first, second) =
            if pin_to == PinTo::Top { (&pinned, &unpinned) } else { (&unpinned, &pinned) };
        let index = first.iter().position(|row| row.item.id == id).or_else(|| {
            let separator = usize::from(!first.is_empty() && !second.is_empty());
            second.iter().position(|row| row.item.id == id).map(|at| first.len() + separator + at)
        });
        if let Some(index) = index {
            self.scroll.scroll_to_item(index);
        }
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // While the input method composes, the keys are its own.
        if !self.marked.is_empty() {
            return;
        }
        let Some(key) = key_of(&event.keystroke) else { return };
        let mods = mods_of(event.keystroke.modifiers);
        match cx.global_mut::<Shell>().app.key_down(key, mods) {
            Some(effects) => {
                cx.stop_propagation();
                self.fit(window, cx);
                Self::later(effects, cx);
            }
            // Not the popup's: editing keys of the search field. Text
            // itself arrives through the input handler below.
            None if key == Key::Delete && mods.is_empty() => {
                cx.stop_propagation();
                let mut query = Self::query(cx);
                query.pop();
                self.set_query(&query, window, cx);
            }
            None if key == Key::Char('v') && mods == Mods::COMMAND => {
                cx.stop_propagation();
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let line = text.lines().next().unwrap_or_default();
                    let query = Self::query(cx) + line;
                    self.set_query(&query, window, cx);
                }
            }
            None => {}
        }
    }

    fn row(&self, target: Target, selected: bool, theme: &Theme, shell: &Shell) -> Stateful<Div> {
        let id = match target {
            Target::Item(id) => ("row", id as u64),
            Target::Footer(entry) => ("footer", entry as u64),
        };
        div()
            .id(id)
            .h(px(shell.metrics.item_height as f32))
            .w_full()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .rounded(px(shell.metrics.corner_radius as f32))
            .pr(px(layout::ROW_TRAILING_PADDING as f32))
            .when(selected, |row| {
                row.bg(theme.accent.opacity(layout::SELECTION_OPACITY as f32))
                    .text_color(theme.on_accent)
            })
    }

    fn listeners(row: Stateful<Div>, target: Target, cx: &mut Context<Self>) -> Stateful<Div> {
        row.on_hover(cx.listener(move |_, hovered: &bool, _, cx| {
            if *hovered {
                cx.global_mut::<Shell>().app.hovered(target);
                cx.notify();
            }
        }))
        .on_click(cx.listener(move |_, _: &ClickEvent, window, cx| {
            let mods = mods_of(window.modifiers());
            let effects = cx.global_mut::<Shell>().app.clicked(target, mods);
            Self::later(effects, cx);
        }))
    }
}

/// A row's title, with what the search matched set apart.
fn title(text: &str, ranges: &[Range<usize>], settings: &Settings, theme: &Theme) -> StyledText {
    // Rows are one line; a title kept without symbols can still hold breaks.
    let text: String = text.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect();
    let style = match settings.highlight_match {
        HighlightMatch::Bold => {
            HighlightStyle { font_weight: Some(FontWeight::BOLD), ..Default::default() }
        }
        HighlightMatch::Italic => {
            HighlightStyle { font_style: Some(FontStyle::Italic), ..Default::default() }
        }
        HighlightMatch::Underline => HighlightStyle {
            underline: Some(UnderlineStyle { thickness: px(1.0), ..Default::default() }),
            ..Default::default()
        },
        HighlightMatch::Color => HighlightStyle { color: Some(theme.accent), ..Default::default() },
    };
    // The search counts characters; the text is styled by bytes.
    let offsets: Vec<usize> = text.char_indices().map(|(at, _)| at).chain([text.len()]).collect();
    let highlights: Vec<(Range<usize>, HighlightStyle)> = ranges
        .iter()
        .filter(|range| range.start < range.end && range.end < offsets.len())
        .map(|range| (offsets[range.start]..offsets[range.end], style))
        .collect();
    StyledText::new(text).with_highlights(highlights)
}

fn separator(theme: &Theme) -> Div {
    let padding = px(layout::SEPARATOR_PADDING as f32);
    div().w_full().flex_none().px(padding).py(padding).child(div().h(px(1.0)).bg(theme.separator))
}

impl Render for Popup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shell = cx.global::<Shell>();
        let (app, metrics) = (&shell.app, shell.metrics);
        let settings = &app.settings;
        let theme = Theme::of(window, shell.accent);
        let selection = app.selection();
        let held = app.mods();
        let leading = px(layout::row_leading_padding(settings) as f32);

        // Everything is read out of the core first; the listeners below
        // need the context back.
        struct Line {
            target: Target,
            title: StyledText,
            shortcut: Option<String>,
            selected: bool,
        }
        let line = |row: &hepatis_core::history::Row<'_>| {
            let target = Target::Item(row.item.id);
            let shortcut = row.key.and_then(|key| {
                visible_shortcut(&row_shortcuts(key, settings), held).map(|s| s.to_string())
            });
            Line {
                target,
                title: title(&row.item.title, row.highlight, settings, &theme),
                shortcut,
                selected: selection == Some(target),
            }
        };
        let pinned: Vec<Line> = app.history.pinned_rows().iter().map(line).collect();
        let unpinned: Vec<Line> = app.history.unpinned_rows().iter().map(line).collect();
        let (first, second) =
            if settings.pin_to == PinTo::Top { (pinned, unpinned) } else { (unpinned, pinned) };
        let footer: Vec<(Entry, bool)> = app
            .footer()
            .into_iter()
            .map(|entry| (entry, selection == Some(Target::Footer(entry))))
            .collect();
        let query = app.history.query().to_string();
        let (show_title, show_search) = (settings.show_title, app.search_visible());
        let rows: Vec<Stateful<Div>> = {
            let between = !first.is_empty() && !second.is_empty();
            let mut rows = Vec::new();
            let add = |lines: Vec<Line>, rows: &mut Vec<Stateful<Div>>| {
                for line in lines {
                    let shortcut_color = if line.selected { theme.on_accent } else { theme.text };
                    let row = self
                        .row(line.target, line.selected, &theme, shell)
                        .pl(leading)
                        .child(div().flex_1().min_w_0().truncate().child(line.title))
                        .children(line.shortcut.map(|shortcut| {
                            div()
                                .flex_none()
                                .text_color(shortcut_color)
                                .opacity(layout::SHORTCUT_OPACITY as f32)
                                .child(shortcut)
                        }));
                    rows.push(row);
                }
            };
            add(first, &mut rows);
            let split = rows.len();
            add(second, &mut rows);
            if between {
                rows.insert(split, div().id("between").child(separator(&theme)));
            }
            rows
        };
        let footer_rows: Vec<(Stateful<Div>, Entry)> = footer
            .iter()
            .map(|(entry, selected)| {
                let shortcut_color = if *selected { theme.on_accent } else { theme.text };
                let row = self
                    .row(Target::Footer(*entry), *selected, &theme, shell)
                    .pl(leading)
                    .child(div().flex_1().child(entry.title()))
                    .children(entry.shortcut().map(|shortcut| {
                        div()
                            .flex_none()
                            .text_color(shortcut_color)
                            .opacity(layout::SHORTCUT_OPACITY as f32)
                            .child(shortcut.to_string())
                    }));
                (row, *entry)
            })
            .collect();
        let item_targets: Vec<Option<Target>> = {
            let shell = cx.global::<Shell>();
            let ids = |rows: Vec<hepatis_core::history::Row<'_>>| {
                rows.iter().map(|row| Some(Target::Item(row.item.id))).collect::<Vec<_>>()
            };
            let (pinned, unpinned) =
                (ids(shell.app.history.pinned_rows()), ids(shell.app.history.unpinned_rows()));
            let (mut first, second) = if shell.app.settings.pin_to == PinTo::Top {
                (pinned, unpinned)
            } else {
                (unpinned, pinned)
            };
            if !first.is_empty() && !second.is_empty() {
                first.push(None);
            }
            first.extend(second);
            first
        };
        let window_radius = px(metrics.window_corner_radius() as f32);
        let padding = px(layout::HORIZONTAL_PADDING as f32);
        let vertical = px(layout::VERTICAL_PADDING as f32);

        let rows: Vec<Stateful<Div>> = rows
            .into_iter()
            .zip(item_targets)
            .map(|(row, target)| match target {
                Some(target) => Self::listeners(row, target, cx),
                None => row,
            })
            .collect();
        let footer_rows: Vec<Stateful<Div>> = footer_rows
            .into_iter()
            .map(|(row, entry)| Self::listeners(row, Target::Footer(entry), cx))
            .collect();

        let field = div()
            .flex_1()
            .h(px(layout::SEARCH_FIELD_HEIGHT as f32))
            .flex()
            .items_center()
            .gap_1()
            .px_1()
            .rounded(px(5.0))
            .bg(theme.field)
            .child(
                svg()
                    .path(SEARCH_ICON)
                    .size(px(layout::SEARCH_ICON_SIZE as f32))
                    .flex_none()
                    .text_color(theme.secondary),
            )
            .child(if query.is_empty() && self.marked.is_empty() {
                div().flex_1().truncate().text_color(theme.secondary).child(PLACEHOLDER)
            } else {
                div()
                    .flex_1()
                    .flex()
                    .truncate()
                    .child(query)
                    .child(div().underline().child(self.marked.clone()))
            });
        let header = div()
            .w_full()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .py(vertical)
            .when(show_title, |header| {
                header.child(div().pl(leading).text_color(theme.secondary).child(TITLE))
            })
            .when(show_search, |header| header.child(field));

        let entity = cx.entity();
        let focus = self.focus.clone();
        div()
            .id("popup")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .px(padding)
            .rounded(window_radius)
            .bg(theme.background)
            .text_color(theme.text)
            .text_size(px(FONT_SIZE))
            .font_family(".SystemUIFont")
            .on_key_down(cx.listener(Self::key_down))
            .on_modifiers_changed(cx.listener(|_, event: &ModifiersChangedEvent, _, cx| {
                let mods = mods_of(event.modifiers);
                let effects = cx.global_mut::<Shell>().app.mods_changed(mods);
                Self::later(effects, cx);
            }))
            .on_mouse_move(cx.listener(|_, _, _, cx| {
                let app = &mut cx.global_mut::<Shell>().app;
                let before = app.selection();
                app.mouse_moved();
                if app.selection() != before {
                    cx.notify();
                }
            }))
            // The search field has no element of its own to hold the
            // keyboard: the popup does, and takes the text here.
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
            .when(show_title || show_search, |popup| popup.child(header))
            .when(!show_title && !show_search, |popup| popup.pt(vertical))
            .child(
                div()
                    .id("history")
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(rows),
            )
            .when(!footer_rows.is_empty(), |popup| {
                popup.child(separator(&theme)).children(footer_rows).pb(vertical)
            })
    }
}

/// The search field's text is the query plus what is being composed; the
/// caret is always at its end.
impl Popup {
    fn text(&self, cx: &Context<Self>) -> String {
        Self::query(cx) + &self.marked
    }
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

impl EntityInputHandler for Popup {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        let units: Vec<u16> = self.text(cx).encode_utf16().collect();
        let end = range_utf16.end.min(units.len());
        let start = range_utf16.start.min(end);
        actual_range.replace(start..end);
        Some(String::from_utf16_lossy(&units[start..end]))
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let end = utf16_len(&self.text(cx));
        Some(UTF16Selection { range: end..end, reversed: false })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        let start = utf16_len(&Self::query(cx));
        (!self.marked.is_empty()).then(|| start..start + utf16_len(&self.marked))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.text(cx);
        self.marked.clear();
        self.set_query(&query, window, cx);
    }

    fn replace_text_in_range(
        &mut self,
        _range_utf16: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Typed text and the input method's result both go at the end.
        self.marked.clear();
        let line: String = text.chars().filter(|c| !c.is_control()).collect();
        let query = Self::query(cx) + &line;
        self.set_query(&query, window, cx);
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
        self.field = Some(element_bounds);
        self.field
    }

    fn character_index_for_point(
        &mut self,
        _point: gpui::Point<Pixels>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(utf16_len(&self.text(cx)))
    }
}
