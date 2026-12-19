//! The popup, laid out as Maccy's: a title and a search field, the pins,
//! the history, and the footer.

use std::borrow::Cow;
use std::cell::Cell;
use std::ffi::c_void;
use std::ops::Range;
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AppContext, AssetSource, Bounds, ClickEvent, ClipboardItem, Context, Div, ElementInputHandler,
    EntityInputHandler, FocusHandle, FontStyle, FontWeight, HighlightStyle, InteractiveElement,
    IntoElement, KeyDownEvent, ModifiersChangedEvent, ParentElement, Pixels, Render, ScrollHandle,
    SharedString, Stateful, StatefulInteractiveElement, Styled, StyledText, Subscription,
    UTF16Selection, UnderlineStyle, Window, canvas, div, img, prelude::FluentBuilder, px, svg,
};
use hepatis_core::edit::{Edited, LineEdit};
use hepatis_core::footer::Entry;
use hepatis_core::keys::{row_shortcuts, visible_shortcut};
use hepatis_core::l10n::t;
use hepatis_core::layout::Rect;
use hepatis_core::layout::{self, Chrome, Metrics};
use hepatis_core::settings::{HighlightMatch, PinTo, Settings};
use hepatis_core::{Effect, Target};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::field::{self, byte_of, utf16_len};
use crate::hotkey::{key_of, mods_of};
use crate::images::{self, Picture};
use crate::preview::{self, TextCache};
use crate::shell::{self, Shell};
use crate::theme::Theme;

const TITLE: &str = "Hepatis";
const PLACEHOLDER: &str = "type to search…";
const FONT_SIZE: f32 = 13.0;
/// How long a frame set by the popup takes to settle (it animates 0.2 s).
const FITTING: Duration = Duration::from_millis(400);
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
pub fn height(shell: &Shell) -> f64 {
    let (app, metrics) = (&shell.app, shell.metrics);
    let (pinned, unpinned) = (app.history.pinned_rows(), app.history.unpinned_rows());
    let mut list: f64 =
        pinned.iter().chain(&unpinned).map(|row| images::row_height(shell, row.item)).sum();
    if !pinned.is_empty() && !unpinned.is_empty() {
        list += SEPARATOR_HEIGHT;
    }
    let chrome = Chrome { header: header_height(app), footer: footer_height(app, metrics) };
    layout::popup_height(list, chrome, metrics, &app.settings, preview_needs(shell))
}

/// What the open preview needs to show all of itself, as Maccy's does.
fn preview_needs(shell: &Shell) -> Option<f64> {
    let app = &shell.app;
    let id = app.preview_open().then(|| app.selected_item()).flatten()?;
    let item = app.history.get(id)?;
    let image = shell.images.ready(id).map(|r| (f64::from(r.width), f64::from(r.height)));
    let image = image.or(item.has_image().then_some((1.0, 1.0)));
    // First and last copy, number of copies; the Source and its rows when
    // opened; for an image its dimensions and size.
    let source = crate::preview::source_view(shell, item);
    let rows = if shell.source_open == Some(id) { source.rows.len() } else { 0 };
    let lines =
        3 + usize::from(source.place.is_some()) + rows + if item.has_image() { 2 } else { 0 };
    Some(layout::preview_height(image, app.settings.preview_width - 24.0, lines))
}

/// What stands in a row in place of its title.
enum RowImage {
    Title,
    /// Still being read: the row keeps its room.
    Loading,
    Thumbnail(Arc<gpui::Image>, (f64, f64)),
}

pub struct Popup {
    focus: FocusHandle,
    /// What the input method is still composing; not yet part of the search.
    marked: String,
    /// The search field's text, caret and selection. The search itself
    /// runs 0.2 s after the last edit, as in Maccy; until then `typed`.
    edit: LineEdit,
    typed: bool,
    typing: u64,
    /// Where the field's text starts, to put the caret where it is clicked.
    text_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// A drag in the field extends the selection.
    selecting: bool,
    scroll: ScrollHandle,
    /// Where the search field is, for the input method's candidates.
    field: Option<Bounds<Pixels>>,
    /// The popup closes when it loses the keyboard, once it has had it.
    was_active: bool,
    /// The window's NSView, to move it: GPUI only resizes from the bottom left.
    view: Option<NonNull<c_void>>,
    /// The preview is drawn, and on which side: on the left when the right
    /// would leave the screen.
    preview_shown: bool,
    preview_left: bool,
    preview_text: TextCache,
    _activation: Subscription,
    _bounds: Subscription,
    /// Until then a change of the window's frame is this popup's own doing
    /// (opening, fitting the list, the preview); after, the user's.
    fitting_until: Instant,
    saving: u64,
}

impl Popup {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let bounds = cx.observe_window_bounds(window, |this, window, cx| this.moved(window, cx));
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.was_active = true;
            } else if this.was_active && !cx.global::<Shell>().confirming {
                cx.defer(shell::close);
            }
        });
        let view = match window.window_handle().map(|handle| handle.as_raw()) {
            Ok(RawWindowHandle::AppKit(handle)) => Some(handle.ns_view),
            _ => None,
        };
        Self {
            focus: cx.focus_handle(),
            marked: String::new(),
            edit: LineEdit::new(cx.global::<Shell>().app.history.query()),
            typed: false,
            typing: 0,
            text_bounds: Rc::new(Cell::new(None)),
            selecting: false,
            scroll: ScrollHandle::new(),
            field: None,
            was_active: false,
            view,
            preview_shown: false,
            preview_left: false,
            preview_text: TextCache::default(),
            _activation: activation,
            _bounds: bounds,
            fitting_until: Instant::now() + FITTING,
            saving: 0,
        }
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    /// The window's NSView, for what AppKit does to it directly.
    pub fn ns_view(&self) -> Option<NonNull<c_void>> {
        self.view
    }

    /// Effects may close this window, so they wait until the event is over.
    pub fn later(effects: Vec<Effect>, cx: &mut Context<Self>) {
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

    /// The core may change the query itself (⌃U, ⌃W, a clear); the field
    /// follows, unless it holds an edit the search has not seen yet.
    fn sync(&mut self, cx: &Context<Self>) {
        let query = Self::query(cx);
        if !self.typed && self.edit.text() != query {
            self.edit.set_text(&query);
        }
    }

    /// The field's text changed: the search follows 0.2 s after the last
    /// change.
    fn typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.typed = true;
        self.typing += 1;
        let typing = self.typing;
        let delay = Duration::from_secs_f64(layout::SEARCH_THROTTLE_SECONDS);
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.typing == typing {
                    this.flush(window, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Runs the search for what is typed now, without waiting.
    fn flush(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.typed {
            self.typed = false;
            let query = self.edit.text().to_string();
            self.set_query(&query, window, cx);
        }
    }

    /// Makes the window as tall as its list, up to the size the user chose,
    /// keeping its top edge still; and wider by the preview while it shows.
    pub fn fit(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let shell = cx.global::<Shell>();
        let settings = &shell.app.settings;
        let (content, extra) = (settings.window_size.0, settings.preview_width);
        let preview = shell.app.preview_open();
        let wanted = height(shell);
        let Some(view) = self.view else { return };
        let Some((frame, screen)) = hepatis_macos::window::frame(view) else { return };
        let mut x = frame.x;
        if preview != self.preview_shown {
            if preview {
                self.preview_left = frame.x + content + extra > screen.max_x();
                if self.preview_left {
                    x -= extra;
                }
            } else if self.preview_left {
                x += extra;
                self.preview_left = false;
            }
            self.preview_shown = preview;
        }
        let width = content + if preview { extra } else { 0.0 };
        let to = Rect::new(x, frame.max_y() - wanted, width, wanted);
        let same = (to.x - frame.x).abs() < 0.5
            && (to.width - frame.width).abs() < 0.5
            && (to.height - frame.height).abs() < 0.5;
        if same {
            return;
        }
        // AppKit reports the resize to GPUI at once, which must not be in
        // the middle of an update: it waits for this one to end.
        self.fitting_until = Instant::now() + FITTING;
        cx.spawn(async move |_, _| {
            hepatis_macos::window::set_frame(view, to, layout::RESIZE_SECONDS);
        })
        .detach();
    }

    /// The user moved or resized the popup: its size and place are kept,
    /// the list's and the preview's widths apart, as Maccy keeps them.
    fn moved(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if Instant::now() < self.fitting_until {
            return;
        }
        let Some(view) = self.view else { return };
        let Some((frame, screen)) = hepatis_macos::window::frame(view) else { return };
        let pointer = hepatis_macos::desktop::pointer();
        let settings = &mut cx.global_mut::<Shell>().app.settings;
        let open = self.preview_shown.then_some(self.preview_left);
        let (content, preview) = layout::resized(
            frame.width,
            pointer.x - frame.x,
            open,
            settings.window_size.0,
            settings.preview_width,
        );
        settings.window_size = (content, frame.height.round());
        settings.preview_width = preview;
        // The place kept is the list's, without a preview on its left.
        let list_x = if open == Some(true) { frame.x + preview } else { frame.x };
        let list = Rect::new(list_x, frame.y, content, frame.height);
        settings.window_position = layout::remembered_position(list, content, screen);
        // Saved once the dragging stops.
        self.saving += 1;
        let saving = self.saving;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(500)).await;
            let _ = this.update(cx, |this, cx| {
                if this.saving == saving {
                    Self::later(vec![Effect::SaveSettings], cx);
                }
            });
        })
        .detach();
        cx.notify();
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
        // The popup's keys act on what was typed, even within the 0.2 s.
        self.flush(window, cx);
        self.sync(cx);
        if let Some(effects) = cx.global_mut::<Shell>().app.key_down(key, mods) {
            cx.stop_propagation();
            self.fit(window, cx);
            Self::later(effects, cx);
            return;
        }
        // Not the popup's: perhaps the search field's. Text itself arrives
        // through the input handler below.
        match self.edit.key(key, mods) {
            Edited::No => return,
            Edited::Moved => cx.notify(),
            Edited::Changed => self.typed(window, cx),
            Edited::Copy(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                if self.edit.text() != Self::query(cx) {
                    self.typed(window, cx);
                }
            }
            Edited::Paste => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.edit.insert(text.lines().next().unwrap_or_default());
                    self.typed(window, cx);
                }
            }
        }
        cx.stop_propagation();
    }

    /// A click in the search field puts the caret under the pointer; with
    /// ⇧, or dragged, it selects.
    fn caret_at(&mut self, x: Pixels, extend: bool, window: &mut Window) {
        let Some(bounds) = self.text_bounds.get() else { return };
        let at = field::index_at(&self.edit, x, bounds, FONT_SIZE, window);
        self.edit.place(at, extend);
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
                let effects = cx.global_mut::<Shell>().app.hovered(target);
                Self::later(effects, cx);
            }
        }))
        .on_click(cx.listener(move |_, _: &ClickEvent, window, cx| {
            let mods = mods_of(window.modifiers());
            let effects = cx.global_mut::<Shell>().app.clicked(target, mods);
            Self::later(effects, cx);
        }))
    }
}

/// A pin being dragged, and the picture of it under the pointer.
#[derive(Clone)]
struct PinDrag {
    id: i64,
    title: SharedString,
}

impl Render for PinDrag {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(window, cx.global::<Shell>().accent);
        div()
            .px_2()
            .py_1()
            .max_w(px(300.0))
            .truncate()
            .rounded(px(5.0))
            .bg(theme.accent)
            .text_color(theme.on_accent)
            .text_size(px(FONT_SIZE))
            .child(self.title.clone())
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
        self.sync(cx);
        let shell = cx.global::<Shell>();
        let (app, metrics) = (&shell.app, shell.metrics);
        let settings = &app.settings;
        let theme = Theme::of(window, shell.accent);
        let selection = app.selection();
        let held = app.mods();
        let leading = px(layout::row_leading_padding(settings) as f32);
        let icons = settings.show_application_icons;

        // Everything is read out of the core first; the listeners below
        // need the context back.
        struct Line {
            target: Target,
            title: StyledText,
            /// A thumbnail in place of the title, and the row's height.
            image: RowImage,
            height: f64,
            shortcut: Option<String>,
            selected: bool,
            icon: Option<Arc<gpui::Image>>,
            swatch: Option<gpui::Hsla>,
            /// Kept (HEP-KEEP-004): a dot before the shortcut.
            kept: bool,
        }
        let mut missing = Vec::new();
        let mut line = |row: &hepatis_core::history::Row<'_>| {
            let target = Target::Item(row.item.id);
            let shortcut = row.key.and_then(|key| {
                visible_shortcut(&row_shortcuts(key, settings), held).map(|s| s.to_string())
            });
            // An image nothing can read shows its title, as any row.
            let image = match (row.item.has_image(), shell.images.get(row.item.id)) {
                (false, _) | (true, Some(Picture::Failed)) => RowImage::Title,
                (true, Some(Picture::Ready(ready))) => {
                    RowImage::Thumbnail(ready.thumbnail.clone(), ready.points)
                }
                (true, Some(Picture::Loading)) => RowImage::Loading,
                (true, None) => {
                    missing.push(row.item.id);
                    RowImage::Loading
                }
            };
            Line {
                target,
                title: title(&row.item.title, row.highlight, settings, &theme),
                image,
                height: images::row_height(shell, row.item),
                shortcut,
                selected: selection == Some(target),
                icon: settings
                    .show_application_icons
                    .then(|| shell.icons.get(row.item.icon_app()))
                    .flatten(),
                swatch: settings
                    .show_hex_color_swatch
                    .then(|| hepatis_core::item::hex_color(&row.item.title))
                    .flatten()
                    .map(|(r, g, b)| {
                        let c = |v: u8| v as f32 / 255.0;
                        gpui::Rgba { r: c(r), g: c(g), b: c(b), a: 1.0 }.into()
                    }),
                kept: row.item.kept_at.is_some(),
            }
        };
        let pinned: Vec<Line> = app.history.pinned_rows().iter().map(&mut line).collect();
        let unpinned: Vec<Line> = app.history.unpinned_rows().iter().map(&mut line).collect();
        let (first, second) =
            if settings.pin_to == PinTo::Top { (pinned, unpinned) } else { (unpinned, pinned) };
        let footer: Vec<(Entry, bool)> = app
            .footer()
            .into_iter()
            .map(|entry| (entry, selection == Some(Target::Footer(entry))))
            .collect();
        let (show_title, show_search) = (settings.show_title, app.search_visible());
        let rows: Vec<Stateful<Div>> = {
            let between = !first.is_empty() && !second.is_empty();
            let mut rows = Vec::new();
            let add = |lines: Vec<Line>, rows: &mut Vec<Stateful<Div>>| {
                for line in lines {
                    let shortcut_color = if line.selected { theme.on_accent } else { theme.text };
                    let content = match line.image {
                        RowImage::Thumbnail(thumbnail, (w, h)) => div()
                            .flex_1()
                            .min_w_0()
                            .child(img(thumbnail).w(px(w as f32)).h(px(h as f32))),
                        // Still being read: the row keeps its room.
                        RowImage::Loading => div().flex_1(),
                        RowImage::Title => div().flex_1().min_w_0().truncate().child(line.title),
                    };
                    let icon_side = px(layout::APP_ICON_SIZE as f32);
                    let swatch_side = px(layout::SWATCH_SIZE as f32);
                    let row = self
                        .row(line.target, line.selected, &theme, shell)
                        .h(px(line.height as f32))
                        .pl(if icons { px(layout::APP_ICON_LEADING as f32) } else { leading })
                        .when(icons, |row| {
                            row.child(
                                div()
                                    .flex_none()
                                    .size(icon_side)
                                    .mr(leading)
                                    .children(line.icon.map(|icon| img(icon).size(icon_side))),
                            )
                        })
                        .children(
                            line.swatch.map(|color| {
                                div().flex_none().size(swatch_side).mr(px(5.0)).bg(color)
                            }),
                        )
                        .child(content)
                        .when(line.kept, |row| {
                            let dot: gpui::Hsla =
                                if line.selected { theme.on_accent.into() } else { theme.accent };
                            row.child(
                                div()
                                    .flex_none()
                                    .size(px(layout::KEPT_MARK_SIZE as f32))
                                    .mx(px(5.0))
                                    .rounded_full()
                                    .bg(dot),
                            )
                        })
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

        // Pins are reordered by dragging one onto another, not while searching.
        let draggable: Vec<(i64, SharedString)> = {
            let history = &cx.global::<Shell>().app.history;
            if history.query().is_empty() {
                let rows = history.pinned_rows();
                rows.iter().map(|row| (row.item.id, row.item.title.clone().into())).collect()
            } else {
                Vec::new()
            }
        };
        let rows: Vec<Stateful<Div>> = rows
            .into_iter()
            .zip(item_targets)
            .map(|(row, target)| match target {
                Some(Target::Item(id)) if draggable.iter().any(|(pin, _)| *pin == id) => {
                    let title = draggable.iter().find(|(pin, _)| *pin == id).map(|p| p.1.clone());
                    let drag = PinDrag { id, title: title.unwrap_or_default() };
                    Self::listeners(row, Target::Item(id), cx)
                        .on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
                        .drag_over::<PinDrag>(|style, _, _, _| style.opacity(0.6))
                        .on_drop(cx.listener(move |_, drag: &PinDrag, _, cx| {
                            let effects = cx.global_mut::<Shell>().app.pin_dropped(drag.id, id);
                            Self::later(effects, cx);
                        }))
                }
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
            .child(if self.edit.text().is_empty() && self.marked.is_empty() {
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .truncate()
                    .child(div().w(px(1.0)).h(px(FONT_SIZE + 2.0)).flex_none().bg(theme.text))
                    .child(div().text_color(theme.secondary).child(t(PLACEHOLDER)))
            } else {
                let caret = Some(gpui::Hsla::from(theme.text));
                let at = self.text_bounds.clone();
                field::line(&self.edit, &self.marked, caret, theme.selection, FONT_SIZE, at)
            })
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                    this.flush(window, cx);
                    this.sync(cx);
                    this.caret_at(event.position.x, event.modifiers.shift, window);
                    this.selecting = true;
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, window, cx| {
                if this.selecting && event.pressed_button == Some(gpui::MouseButton::Left) {
                    this.caret_at(event.position.x, true, window);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, _: &gpui::MouseUpEvent, _, _| this.selecting = false),
            );
        let movable = cx.global::<Shell>().app.settings.popup_position
            != hepatis_core::settings::PopupPosition::StatusItem;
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
            .when(show_search, |header| header.child(field))
            // The popup is moved by its background, as Maccy's, except
            // when it hangs from the menu bar icon.
            .when(movable, |header| {
                header.on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                    window.start_window_move()
                })
            });

        // The preview, read out before the listeners need the context.
        let app = &cx.global::<Shell>().app;
        let preview = app.preview_open().then(|| app.selected_item()).flatten();
        let preview = preview.and_then(|id| app.history.get(id)).cloned();
        let content_width = px(app.settings.window_size.0 as f32);
        let preview_width = app.settings.preview_width as f32;
        let preview_left = self.preview_left;
        let image_height = app.settings.image_max_height;
        let preview_text = preview
            .as_ref()
            .filter(|item| !item.has_image())
            .map(|item| self.preview_text.text(cx.global::<Shell>(), item));
        if let Some(item) = preview.as_ref().filter(|item| item.has_image()) {
            missing.push(item.id);
        }
        let scale = window.scale_factor();
        cx.defer(move |cx| {
            let shell = cx.global_mut::<Shell>();
            let history = &shell.app.history;
            let exists = |id| history.get(id).is_some();
            shell.images.prune(image_height, exists);
            if !missing.is_empty() {
                images::load(missing, scale, cx);
            }
        });
        let preview = preview.map(|item| {
            let pane = preview::render(&item, preview_text, &theme, preview_width - 24.0, cx);
            div().w(px(preview_width)).h_full().flex_none().child(pane)
        });

        let entity = cx.entity();
        let focus = self.focus.clone();
        let list = div()
            .w(content_width)
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .px(padding)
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
            .when(show_title || show_search, |list| list.child(header))
            .when(!show_title && !show_search, |list| list.pt(vertical))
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
            .when(!footer_rows.is_empty(), |list| {
                list.child(separator(&theme)).children(footer_rows).pb(vertical)
            });
        let divider =
            preview.is_some().then(|| div().w(px(1.0)).flex_none().my_3().bg(theme.separator));
        div()
            .id("popup")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .when(preview_left, |popup| popup.flex_row_reverse())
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
                let effects = app.mouse_moved();
                if app.selection() != before || !effects.is_empty() {
                    Self::later(effects, cx);
                }
            }))
            .child(list)
            .children(divider)
            .children(preview)
    }
}

/// The search field's text as the input method sees it: what is typed,
/// with what is being composed standing in for the selection.
impl Popup {
    fn text(&self) -> String {
        let range = self.edit.selection();
        let text = self.edit.text();
        format!("{}{}{}", &text[..range.start], self.marked, &text[range.end..])
    }
}

impl EntityInputHandler for Popup {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let units: Vec<u16> = self.text().encode_utf16().collect();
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

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let marked = std::mem::take(&mut self.marked);
        if !marked.is_empty() {
            self.edit.insert(&marked);
            self.typed(window, cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The input method's result replaces what it composed; a range it
        // names otherwise replaces that part of the text.
        if self.marked.is_empty()
            && let Some(range) = range_utf16
        {
            let whole = self.edit.text();
            let range = byte_of(whole, range.start)..byte_of(whole, range.end);
            self.edit.select(range, false);
        }
        self.marked.clear();
        self.edit.insert(text);
        self.typed(window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.marked.is_empty() {
            if let Some(range) = range_utf16 {
                let whole = self.edit.text();
                let range = byte_of(whole, range.start)..byte_of(whole, range.end);
                self.edit.select(range, false);
            }
            // Composing starts by taking the selection's place.
            if !self.edit.selection().is_empty() {
                self.edit.insert("");
                self.typed(window, cx);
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
        self.field = Some(element_bounds);
        self.field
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
