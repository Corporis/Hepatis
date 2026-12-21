//! The settings window: Maccy's five panes — General, Storage, Appearance,
//! Ignore, Advanced — with its labels, and Hooks, which is Hepatis's own
//! (hooks.rs). Every control writes through `shell::change_settings`, so a
//! change takes effect at once.

mod hooks;

use gpui::{
    AppContext, ClickEvent, Context, Div, Entity, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, PathPromptOptions, Render, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, deferred, div, prelude::FluentBuilder, px,
};
use hepatis_core::keys::{ItemAction, Key, Mods, Shortcut};
use hepatis_core::l10n::t;
use hepatis_core::pasteboard as pb;
use hepatis_core::settings::{
    HighlightMatch, MenuIcon, PinTo, PopupPosition, SearchMode, SearchVisibility, Settings, SortBy,
};
use hepatis_macos::{desktop, system};

use crate::corporis_form::{self, Form, Tab};
use crate::field::TextField;
use crate::hotkey::{key_of, mods_of};
use crate::shell::{self, Shell};
use crate::theme::Theme;

pub const WIDTH: f32 = 780.0;
pub const HEIGHT: f32 = 580.0;
const LABEL_WIDTH: f32 = 150.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pane {
    General,
    Hooks,
    Storage,
    Appearance,
    Ignore,
    Advanced,
}

const PANES: [(Pane, &str); 6] = [
    (Pane::General, "General"),
    (Pane::Hooks, "Hooks"),
    (Pane::Storage, "Storage"),
    (Pane::Appearance, "Appearance"),
    (Pane::Ignore, "Ignore"),
    (Pane::Advanced, "Advanced"),
];

#[derive(Clone, Copy, PartialEq)]
enum IgnoreTab {
    Applications,
    Types,
    Regexps,
}

const IGNORE_TABS: [(IgnoreTab, &str); 3] = [
    (IgnoreTab::Applications, "Applications"),
    (IgnoreTab::Types, "Pasteboard types"),
    (IgnoreTab::Regexps, "Regular expressions"),
];

/// The shortcuts that can be recorded.
#[derive(Clone, Copy, PartialEq)]
enum Recorder {
    Open,
    Pin,
    Delete,
    Preview,
    Hooks,
}

impl Recorder {
    fn slot(self, settings: &mut Settings) -> &mut Shortcut {
        match self {
            Recorder::Open => &mut settings.popup_shortcut,
            Recorder::Pin => &mut settings.pin_shortcut,
            Recorder::Delete => &mut settings.delete_shortcut,
            Recorder::Preview => &mut settings.preview_shortcut,
            Recorder::Hooks => &mut settings.post_copy_shortcut,
        }
    }
}

pub struct SettingsView {
    focus: FocusHandle,
    logo: std::sync::Arc<gpui::Image>,
    pane: Pane,
    ignore_tab: IgnoreTab,
    /// The pop-up button whose menu is showing.
    open_picker: Option<&'static str>,
    recording: Option<Recorder>,
    size: Entity<TextField>,
    image_height: Entity<TextField>,
    preview_delay: Entity<TextField>,
    new_type: Entity<TextField>,
    new_regexp: Entity<TextField>,
}

/// A field that sets a number as it is typed.
fn number(
    value: u32,
    set: fn(&mut Settings, u32),
    cx: &mut Context<SettingsView>,
) -> Entity<TextField> {
    cx.new(|cx| {
        TextField::new(&value.to_string(), "", cx).on_change(move |text, cx| {
            if let Ok(n) = text.trim().parse::<u32>() {
                shell::change_settings(cx, |settings| set(settings, n));
            }
        })
    })
}

/// A field whose ⏎ adds its text to a list.
fn adder(
    placeholder: &'static str,
    add: fn(&mut Settings, String),
    cx: &mut Context<SettingsView>,
) -> Entity<TextField> {
    let view = cx.weak_entity();
    cx.new(|cx| {
        TextField::new("", placeholder, cx).on_submit(move |text, cx| {
            let text = text.trim().to_string();
            if !text.is_empty() {
                shell::change_settings(cx, |settings| add(settings, text));
                let _ = view.update(cx, |_, cx| cx.notify());
            }
        })
    })
}

fn push_new(list: &mut Vec<String>, item: String) {
    if !list.contains(&item) {
        list.push(item);
    }
}

impl SettingsView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = cx.global::<Shell>().app.settings.clone();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            focus,
            logo: std::sync::Arc::new(gpui::Image::from_bytes(
                gpui::ImageFormat::Png,
                include_bytes!("../../assets/logo.png").to_vec(),
            )),
            pane: Pane::General,
            ignore_tab: IgnoreTab::Applications,
            open_picker: None,
            recording: None,
            size: number(settings.history_size as u32, |s, n| s.history_size = n as usize, cx),
            image_height: number(settings.image_max_height, |s, n| s.image_max_height = n, cx),
            preview_delay: number(settings.preview_delay_ms, |s, n| s.preview_delay_ms = n, cx),
            new_type: adder("com.example.type", |s, t| push_new(&mut s.ignored_types, t), cx),
            new_regexp: adder("^\\d+$", |s, t| push_new(&mut s.ignore_regexp, t), cx),
        }
    }

    /// Opened on Settings › Hooks, for the snapshots.
    #[cfg(feature = "snapshot")]
    pub fn on_hooks_pane(mut self) -> Self {
        self.pane = Pane::Hooks;
        self
    }

    fn set(cx: &mut Context<Self>, change: impl FnOnce(&mut Settings)) {
        shell::change_settings(cx, change);
        cx.notify();
    }

    fn choose(&mut self, pane: Pane, cx: &mut Context<Self>) {
        self.pane = pane;
        self.open_picker = None;
        self.recording = None;
        cx.notify();
    }

    /// While a shortcut is being recorded, the next key with a modifier is it.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(recorder) = self.recording else {
            if let Some(next) = corporis_form::navigate(
                event,
                window,
                cx,
                &self.focus,
                &PANES.map(|(pane, _)| pane),
                self.pane,
            ) {
                self.choose(next, cx);
            }
            return;
        };
        cx.stop_propagation();
        let Some(key) = key_of(&event.keystroke) else { return };
        let mods = mods_of(event.keystroke.modifiers);
        if key == Key::Escape && mods.is_empty() {
            self.recording = None;
        } else if !mods.is_empty() && !matches!(key, Key::Return | Key::KeypadEnter | Key::Escape) {
            self.recording = None;
            Self::set(cx, |settings| *recorder.slot(settings) = Shortcut::new(key, mods));
        }
        cx.notify();
    }

    fn button(id: impl Into<gpui::ElementId>, theme: &Theme) -> Stateful<Div> {
        div()
            .id(id)
            .h(px(22.0))
            .px_2()
            .flex()
            .flex_none()
            .items_center()
            .rounded(px(5.0))
            .bg(theme.control)
            .border_1()
            .border_color(theme.border)
    }

    fn checkbox(
        id: &'static str,
        label: &'static str,
        on: bool,
        toggle: fn(&mut Settings),
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        check(id, label, on, theme)
            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| Self::set(cx, toggle)))
    }

    /// A pop-up button: the choice made, and on a click the choices.
    fn picker<T: Copy + PartialEq + 'static, L: AsRef<str>>(
        &self,
        id: &'static str,
        options: &[(T, L)],
        current: T,
        set: fn(&mut Settings, T),
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let label = options
            .iter()
            .find(|(value, _)| *value == current)
            .map_or(String::new(), |(_, l)| t(l.as_ref()).to_string());
        let button = Self::button(id, theme)
            .gap_2()
            .child(label)
            .child(div().text_color(theme.secondary).child("⌄"))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.open_picker = if this.open_picker == Some(id) { None } else { Some(id) };
                cx.notify();
            }));
        let menu = (self.open_picker == Some(id)).then(|| {
            let choices = options.iter().enumerate().map(|(index, (value, label))| {
                let value = *value;
                div()
                    .id((id, index))
                    .h(px(22.0))
                    .px_2()
                    .flex()
                    .items_center()
                    .gap_1()
                    .rounded(px(4.0))
                    .hover(|choice| choice.bg(theme.accent).text_color(theme.on_accent))
                    .child(div().w(px(12.0)).child(if value == current { "✓" } else { "" }))
                    .child(t(label.as_ref()).to_string())
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.open_picker = None;
                        Self::set(cx, |settings| set(settings, value));
                    }))
            });
            let menu = div()
                .id((id, usize::MAX))
                .absolute()
                .top(px(24.0))
                .left_0()
                .occlude()
                .p_1()
                .flex()
                .flex_col()
                .rounded(px(6.0))
                .bg(theme.window)
                .border_1()
                .border_color(theme.border)
                .shadow_lg()
                .whitespace_nowrap()
                .children(choices)
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.open_picker = None;
                    cx.notify();
                }));
            deferred(menu)
        });
        div().relative().flex().child(button).children(menu)
    }

    fn recorder(
        &self,
        which: Recorder,
        id: &'static str,
        shortcut: Shortcut,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let recording = self.recording == Some(which);
        Self::button(id, theme)
            .w(px(130.0))
            .justify_center()
            .when(recording, |button| button.border_color(theme.accent).text_color(theme.secondary))
            .child(if recording {
                t("Press shortcut…").to_string()
            } else {
                shortcut.to_string()
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.recording = if recording { None } else { Some(which) };
                window.focus(&this.focus, cx);
                cx.notify();
            }))
    }

    /// A number field with − and + beside it.
    fn stepper(
        field: &Entity<TextField>,
        id: &'static str,
        read: fn(&Settings) -> u32,
        write: fn(&mut Settings, u32),
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let step = |label: &'static str, by: i64, index: usize, cx: &mut Context<Self>| {
            let field = field.clone();
            Self::button((id, index), theme).child(label).on_click(cx.listener(
                move |_, _: &ClickEvent, _, cx| {
                    Self::set(cx, |settings| {
                        let next = (read(settings) as i64 + by).max(0) as u32;
                        write(settings, next);
                    });
                    let now = read(&cx.global::<Shell>().app.settings);
                    field.update(cx, |field, cx| field.set_text(&now.to_string(), cx));
                },
            ))
        };
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(div().w(px(70.0)).child(field.clone()))
            .child(step("−", -1, 0, cx))
            .child(step("+", 1, 1, cx))
    }

    /// The rows of an ignore list, each with a button that removes it.
    fn list(
        id: &'static str,
        items: &[String],
        remove: fn(&mut Settings, usize),
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let rows = items.iter().enumerate().map(|(index, item)| {
            div()
                .h(px(22.0))
                .px_2()
                .flex()
                .flex_none()
                .items_center()
                .gap_2()
                .when(index % 2 == 1, |row| row.bg(theme.field))
                .child(div().flex_1().min_w_0().truncate().child(item.clone()))
                .child(
                    div().id((id, index)).px_1().text_color(theme.secondary).child("✕").on_click(
                        cx.listener(move |_, _: &ClickEvent, _, cx| {
                            Self::set(cx, |settings| remove(settings, index));
                        }),
                    ),
                )
        });
        div()
            .id(id)
            .h(px(200.0))
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .rounded(px(5.0))
            .bg(theme.control)
            .border_1()
            .border_color(theme.border)
            .children(rows)
    }

    fn general(&self, settings: &Settings, theme: &Theme, cx: &mut Context<Self>) -> Div {
        // Which modifiers do what follows from the two checkboxes.
        let held = |action: ItemAction| {
            [Mods::COMMAND, Mods::OPTION, Mods::OPTION | Mods::SHIFT, Mods::COMMAND | Mods::SHIFT]
                .into_iter()
                .find(|mods| ItemAction::from_mods(*mods, settings) == Some(action))
                .map_or(String::new(), |mods| mods.to_string())
        };
        let modifiers = [
            held(ItemAction::Copy),
            held(ItemAction::Paste),
            held(ItemAction::PasteWithoutFormatting),
        ]
        .iter()
        .fold(
            t("Customize the behavior when selecting item:\n• Select with {} pressed to copy item.\n• Select with {} pressed to copy and paste item.\n• Select with {} pressed to copy, clear formatting, and paste item.").to_string(),
            |text, mods| text.replacen("{}", mods, 1),
        );
        const MODES: [(SearchMode, &str); 4] = [
            (SearchMode::Exact, "Exact"),
            (SearchMode::Fuzzy, "Fuzzy"),
            (SearchMode::Regexp, "Regular expressions"),
            (SearchMode::Mixed, "Mixed"),
        ];
        // Whether Hepatis opens at login is the system's to remember.
        let launch = check("launch", "Launch at login", system::launches_at_login(), theme)
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                let on = !system::launches_at_login();
                if let Err(error) = system::set_launch_at_login(on) {
                    eprintln!("hepatis: cannot change launch at login: {error}");
                }
                cx.notify();
            }));
        let notifications = div()
            .id("notifications")
            .text_color(theme.accent)
            .cursor_pointer()
            .child("Notifications and Sounds")
            .on_click(|_, _, _| system::open_url(&system::notification_settings_url()));
        pane()
            .child(row("", launch))
            .child(separator_line(theme))
            .child(row(
                "Open:",
                self.recorder(Recorder::Open, "open", settings.popup_shortcut, theme, cx),
            ))
            .child(row(
                "Pin:",
                self.recorder(Recorder::Pin, "pin", settings.pin_shortcut, theme, cx),
            ))
            .child(row(
                "Delete:",
                self.recorder(Recorder::Delete, "delete", settings.delete_shortcut, theme, cx),
            ))
            .child(row(
                "Preview:",
                self.recorder(Recorder::Preview, "preview", settings.preview_shortcut, theme, cx),
            ))
            .child(row(
                "Search:",
                self.picker(
                    "search",
                    &MODES,
                    settings.search_mode,
                    |s, v| s.search_mode = v,
                    theme,
                    cx,
                ),
            ))
            .child(row(
                "Behavior:",
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(Self::checkbox(
                        "paste",
                        "Paste automatically",
                        settings.paste_by_default,
                        |s| s.paste_by_default = !s.paste_by_default,
                        theme,
                        cx,
                    ))
                    .child(Self::checkbox(
                        "plain",
                        "Paste without formatting",
                        settings.remove_formatting_by_default,
                        |s| s.remove_formatting_by_default = !s.remove_formatting_by_default,
                        theme,
                        cx,
                    ))
                    .child(note(modifiers, theme)),
            ))
            .child(separator_line(theme))
            .child(row("", notifications))
    }

    fn storage(&self, settings: &Settings, theme: &Theme, cx: &mut Context<Self>) -> Div {
        fn toggle(settings: &mut Settings, group: &[&str]) {
            if group.iter().any(|kind| settings.is_enabled(kind)) {
                settings.enabled_types.retain(|kind| !group.contains(&kind.as_str()));
            } else {
                settings.enabled_types.extend(group.iter().map(|kind| kind.to_string()));
            }
        }
        let on = |group: &[&str]| group.iter().any(|kind| settings.is_enabled(kind));
        const SORTS: [(SortBy, &str); 3] = [
            (SortBy::LastCopiedAt, "Time of last copy"),
            (SortBy::FirstCopiedAt, "Time of first copy"),
            (SortBy::NumberOfCopies, "Number of copies"),
        ];
        let bytes = cx.global::<Shell>().app.history.store_size();
        let on_disk = if bytes >= 1_000_000 {
            format!("{:.1} MB", bytes as f64 / 1e6)
        } else {
            format!("{} KB", bytes.div_ceil(1000))
        };
        pane()
            .child(row(
                "Save:",
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(Self::checkbox(
                        "files",
                        "Files",
                        on(&pb::FILES),
                        |s| toggle(s, &pb::FILES),
                        theme,
                        cx,
                    ))
                    .child(Self::checkbox(
                        "images",
                        "Images",
                        on(&pb::IMAGES),
                        |s| toggle(s, &pb::IMAGES),
                        theme,
                        cx,
                    ))
                    .child(Self::checkbox(
                        "text",
                        "Text",
                        on(&pb::TEXT),
                        |s| toggle(s, &pb::TEXT),
                        theme,
                        cx,
                    ))
                    .child(note("Change what types of copied content should be stored.", theme)),
            ))
            .child(row(
                "Storage|Size:",
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(Self::stepper(
                        &self.size,
                        "size",
                        |s| s.history_size as u32,
                        |s, n| s.history_size = n as usize,
                        theme,
                        cx,
                    ))
                    .child(div().text_color(theme.secondary).child(on_disk)),
            ))
            .child(row(
                "Sort by:",
                self.picker("sort", &SORTS, settings.sort_by, |s, v| s.sort_by = v, theme, cx),
            ))
    }

    fn appearance(&self, settings: &Settings, theme: &Theme, cx: &mut Context<Self>) -> Div {
        const POSITIONS: [(PopupPosition, &str); 5] = [
            (PopupPosition::Cursor, "Cursor"),
            (PopupPosition::StatusItem, "Menu icon"),
            (PopupPosition::Window, "Window center"),
            (PopupPosition::Center, "Screen center"),
            (PopupPosition::LastPosition, "Last position"),
        ];
        const PIN_TO: [(PinTo, &str); 2] = [(PinTo::Top, "Top"), (PinTo::Bottom, "Bottom")];
        const HIGHLIGHTS: [(HighlightMatch, &str); 4] = [
            (HighlightMatch::Bold, "Bold"),
            (HighlightMatch::Color, "Color"),
            (HighlightMatch::Italic, "Italic"),
            (HighlightMatch::Underline, "Underline"),
        ];
        const VISIBILITY: [(SearchVisibility, &str); 2] = [
            (SearchVisibility::Always, "Always"),
            (SearchVisibility::DuringSearch, "During search"),
        ];
        let check = Self::checkbox;
        // With more than one screen, the centre and the last position are
        // on a screen of the user's choosing.
        let names = desktop::screen_names();
        let on_a_screen = names.len() > 1
            && matches!(
                settings.popup_position,
                PopupPosition::Center | PopupPosition::LastPosition
            );
        let screens: Vec<(usize, String)> = std::iter::once((0, "Active screen".to_string()))
            .chain(names.into_iter().enumerate().map(|(i, name)| (i + 1, name)))
            .collect();
        let can_reset = settings.popup_position == PopupPosition::LastPosition
            && settings.window_position != Settings::default().window_position;
        const MENU_ICONS: [(MenuIcon, &str); 4] = [
            (MenuIcon::Hepatis, "Hepatis"),
            (MenuIcon::Clipboard, "Clipboard"),
            (MenuIcon::Scissors, "Scissors"),
            (MenuIcon::Paperclip, "Paperclip"),
        ];
        pane()
            .child(row(
                "Popup at:",
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(self.picker("popup-at", &POSITIONS, settings.popup_position, |s, v| s.popup_position = v, theme, cx))
                    .children(on_a_screen.then(|| {
                        self.picker("popup-screen", &screens, settings.popup_screen, |s, v| s.popup_screen = v, theme, cx)
                    }))
                    .children(can_reset.then(|| {
                        Self::button("reset-position", theme)
                            .child("↺")
                            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                                Self::set(cx, |s| s.window_position = Settings::default().window_position)
                            }))
                    })),
            ))
            .child(row(
                "Pin to:",
                self.picker("pin-to", &PIN_TO, settings.pin_to, |s, v| s.pin_to = v, theme, cx),
            ))
            .child(row(
                "Image height:",
                Self::stepper(&self.image_height, "image-height", |s| s.image_max_height, |s, n| s.image_max_height = n, theme, cx),
            ))
            .child(row(
                "Preview delay:",
                Self::stepper(&self.preview_delay, "preview-delay", |s| s.preview_delay_ms, |s, n| s.preview_delay_ms = n, theme, cx),
            ))
            .child(row(
                "Highlight matches:",
                self.picker("highlight", &HIGHLIGHTS, settings.highlight_match, |s, v| s.highlight_match = v, theme, cx),
            ))
            .child(row(
                "",
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(check("auto-preview", "Open Preview automatically", settings.open_preview_automatically, |s| s.open_preview_automatically = !s.open_preview_automatically, theme, cx))
                    .child(check("symbols", "Show special symbols", settings.show_special_symbols, |s| s.show_special_symbols = !s.show_special_symbols, theme, cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(check("menu-icon", "Show menu icon", settings.show_in_status_bar, |s| s.show_in_status_bar = !s.show_in_status_bar, theme, cx))
                            .when(settings.show_in_status_bar, |line| {
                                line.child(self.picker("menu-icon-kind", &MENU_ICONS, settings.menu_icon, |s, v| s.menu_icon = v, theme, cx))
                            }),
                    )
                    .child(check("recent", "Show recent copy next to menu icon", settings.show_recent_copy_in_menu_bar, |s| s.show_recent_copy_in_menu_bar = !s.show_recent_copy_in_menu_bar, theme, cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(check("search-field", "Show search field", settings.show_search, |s| s.show_search = !s.show_search, theme, cx))
                            .when(settings.show_search, |line| {
                                line.child(self.picker("search-visibility", &VISIBILITY, settings.search_visibility, |s, v| s.search_visibility = v, theme, cx))
                            }),
                    )
                    .child(check("title", "Show title before search field", settings.show_title, |s| s.show_title = !s.show_title, theme, cx))
                    .child(check("app-icons", "Show application icons", settings.show_application_icons, |s| s.show_application_icons = !s.show_application_icons, theme, cx))
                    .child(check("swatch", "Show hex color swatch", settings.show_hex_color_swatch, |s| s.show_hex_color_swatch = !s.show_hex_color_swatch, theme, cx))
                    .child(check("footer", "Show footer", settings.show_footer, |s| s.show_footer = !s.show_footer, theme, cx))
                    .when(!settings.show_footer, |column| {
                        column.child(note("⚠️ Press ⌘, (command+comma) to open preferences when footer is hidden.", theme))
                    }),
            ))
    }

    fn ignore(&self, settings: &Settings, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let tabs = segments("ignore-tab", &IGNORE_TABS, self.ignore_tab, theme, |tab| {
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.ignore_tab = tab;
                cx.notify();
            })
        });
        let body = match self.ignore_tab {
            IgnoreTab::Applications => {
                let add = Self::button("add-app", theme).child("+").on_click(cx.listener(
                    |_, _: &ClickEvent, _, cx| {
                        let chosen = cx.prompt_for_paths(PathPromptOptions {
                            files: true,
                            directories: false,
                            multiple: true,
                            prompt: None,
                        });
                        cx.spawn(async move |this, cx| {
                            let Ok(Ok(Some(paths))) = chosen.await else { return };
                            let ids: Vec<String> =
                                paths.iter().filter_map(|path| desktop::bundle_id_of(path)).collect();
                            cx.update(|cx| {
                                shell::change_settings(cx, |settings| {
                                    for id in ids {
                                        push_new(&mut settings.ignored_apps, id);
                                    }
                                })
                            });
                            let _ = this.update(cx, |_, cx| cx.notify());
                        })
                        .detach();
                    },
                ));
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(Self::list("apps", &settings.ignored_apps, |s, i| drop(s.ignored_apps.remove(i)), theme, cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(add)
                            .child(Self::checkbox("allowlist", "Ignore all applications except listed", settings.ignore_all_apps_except_listed, |s| s.ignore_all_apps_except_listed = !s.ignore_all_apps_except_listed, theme, cx)),
                    )
                    .child(note("It's possible to ignore copies coming from certain applications.\nPlease note that the way it works is not bullet-proof, so it's better to use pasteboard types when possible.", theme))
            }
            IgnoreTab::Types => {
                let reset = Self::button("reset-types", theme).child("Reset").on_click(cx.listener(
                    |_, _: &ClickEvent, _, cx| {
                        Self::set(cx, |settings| {
                            settings.ignored_types =
                                pb::DEFAULT_IGNORED.iter().map(|kind| kind.to_string()).collect();
                        });
                    },
                ));
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(Self::list("types", &settings.ignored_types, |s, i| drop(s.ignored_types.remove(i)), theme, cx))
                    .child(div().flex().items_center().gap_2().child(div().flex_1().child(self.new_type.clone())).child(reset))
                    .child(note("It's possible to ignore certain pasteboard item types from remembering.\nBy default, some known application-specific types are defined. You can remove them and add any custom types you want.", theme))
            }
            IgnoreTab::Regexps => div()
                .flex()
                .flex_col()
                .gap_2()
                .child(Self::list("regexps", &settings.ignore_regexp, |s, i| drop(s.ignore_regexp.remove(i)), theme, cx))
                .child(self.new_regexp.clone())
                .child(note("It's possible to ignore certain copies from remembering based on defined regular expressions.", theme)),
        };
        div().flex().flex_col().gap_3().child(div().flex().justify_center().child(tabs)).child(body)
    }

    fn advanced(&self, settings: &Settings, theme: &Theme, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(Self::checkbox("turn-off", "Turn off", settings.ignore_events, |s| s.ignore_events = !s.ignore_events, theme, cx))
            .child(note("Temporarily ignore all new copies.\nYou can also click the menu icon with ⌥ pressed.\nTo ignore only the next copy, click with ⌥⇧.", theme))
            .child(div().h(px(1.0)).my_1().bg(theme.separator))
            .child(Self::checkbox("clear-on-quit", "Clear history on quit", settings.clear_on_quit, |s| s.clear_on_quit = !s.clear_on_quit, theme, cx))
            .child(note("Automatically remove all unpinned items before quitting the application.", theme))
            .child(Self::checkbox("clear-clipboard", "Clear the system clipboard too", settings.clear_system_clipboard, |s| s.clear_system_clipboard = !s.clear_system_clipboard, theme, cx))
            .child(note("When enabled, clearing the history would also clear the current system clipboard.", theme))
    }
}

/// A checkbox and its label, without what a click does.
fn check(id: &'static str, label: &'static str, on: bool, theme: &Theme) -> Stateful<Div> {
    let mark = div()
        .size(px(14.0))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(3.5))
        .border_1()
        .border_color(theme.border)
        .text_size(px(10.0))
        .map(|mark| {
            if on {
                mark.bg(theme.accent).text_color(theme.on_accent).child("✓")
            } else {
                mark.bg(theme.control)
            }
        });
    div().id(id).flex().items_center().gap_2().child(mark).child(t(label))
}

/// The line between groups of a pane, as Maccy's sections have.
fn separator_line(theme: &Theme) -> Div {
    div().h(px(1.0)).w_full().bg(theme.border)
}

fn pane() -> Div {
    div().flex().flex_col().gap_3()
}

/// A label, right-aligned, and its control.
fn row(label: &'static str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_start()
        .gap_2()
        .child(
            div()
                .w(px(LABEL_WIDTH))
                .h(px(22.0))
                .flex()
                .flex_none()
                .items_center()
                .justify_end()
                .child(t(label)),
        )
        .child(control)
}

fn note(text: impl Into<SharedString>, theme: &Theme) -> Div {
    let text: SharedString = text.into();
    let text: SharedString = t(&text).to_string().into();
    div().text_size(px(11.0)).text_color(theme.secondary).child(text)
}

/// A row of segments for the tabs of Ignore.
fn segments<T: Copy + PartialEq, L: Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static>(
    id: &'static str,
    options: &[(T, &'static str)],
    current: T,
    theme: &Theme,
    mut on_click: impl FnMut(T) -> L,
) -> Div {
    let items = options.iter().enumerate().map(|(index, (value, label))| {
        div()
            .id((id, index))
            .h(px(22.0))
            .px_3()
            .flex()
            .items_center()
            .rounded(px(5.0))
            .when(*value == current, |segment| segment.bg(theme.accent).text_color(theme.on_accent))
            .child(t(label))
            .on_click(on_click(*value))
    });
    div()
        .flex()
        .flex_none()
        .p(px(2.0))
        .gap(px(2.0))
        .rounded(px(7.0))
        .bg(theme.field)
        .children(items)
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shell = cx.global::<Shell>();
        let theme = Theme::of(window, shell.accent);
        let settings = shell.app.settings.clone();
        let tabs = PANES.map(|(section, name)| {
            let icon = match section {
                Pane::General => "gearshape",
                Pane::Hooks => "terminal",
                Pane::Storage => "internaldrive",
                Pane::Appearance => "paintpalette",
                Pane::Ignore => "nosign",
                Pane::Advanced => "slider.horizontal.3",
            };
            Tab { section, id: name.into(), title: t(name), icon }
        });
        let body = match self.pane {
            Pane::General => self.general(&settings, &theme, cx),
            Pane::Hooks => self.hooks(&settings, &theme, cx),
            Pane::Storage => self.storage(&settings, &theme, cx),
            Pane::Appearance => self.appearance(&settings, &theme, cx),
            Pane::Ignore => self.ignore(&settings, &theme, cx),
            Pane::Advanced => self.advanced(&settings, &theme, cx),
        };
        // Resolve symbols before borrowing the view context for event listeners.
        let icons = tabs.each_ref().map(|tab| {
            let white = theme.dark || (tab.section == self.pane && self.focus.is_focused(window));
            (tab.icon, cx.global::<Shell>().symbols.get(tab.icon, white))
        });
        Form {
            name: "Hepatis",
            version: env!("CARGO_PKG_VERSION"),
            focus: &self.focus,
            tabs: &tabs,
            selected: self.pane,
            window: theme.window,
            sidebar: gpui::rgb(if theme.dark { 0x121720 } else { 0xe9edf3 }),
            separator: theme.border,
            text: theme.text,
            secondary: theme.secondary,
            accent: theme.accent.into(),
            on_accent: theme.on_accent,
            selection: theme.selection.into(),
        }
        .render(
            gpui::img(self.logo.clone()).size(px(30.)),
            |name, _| {
                div()
                    .size(px(18.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .children(
                        icons
                            .iter()
                            .find(|(id, _)| *id == name)
                            .and_then(|(_, icon)| icon.as_ref())
                            .map(|(image, w, h)| {
                                gpui::img(image.clone()).w(px(*w as f32)).h(px(*h as f32))
                            }),
                    )
                    .into_any_element()
            },
            vec![body.into_any_element()],
            Self::choose,
            window,
            cx,
        )
        .id("settings")
        .on_key_down(cx.listener(Self::key_down))
        .font_family(".SystemUIFont")
    }
}
