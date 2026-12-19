//! The running app: the menu bar icon, the system-wide shortcuts, the watch
//! on the pasteboard and on ⌘C, the hooks, and the hands that carry out
//! what the core decides.

use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::NonNull;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use gpui::{
    ActivationPolicy, App, AppContext, Bounds, Global, TitlebarOptions, WindowBackgroundAppearance,
    WindowBounds, WindowHandle, WindowKind, WindowOptions, point, px, size,
};
use hepatis_core::app::EditorContent;
use hepatis_core::capture::{self, Decision};
use hepatis_core::footer::{CLEAR_CONFIRMATION, Entry};
use hepatis_core::item::{Data, Reading};
use hepatis_core::keep::{self, Intent, Outcome};
use hepatis_core::keys::Shortcut;
use hepatis_core::l10n::{self, t};
use hepatis_core::layout::{self, Metrics, Size, Surroundings};
use hepatis_core::pasteboard as pb;
use hepatis_core::settings::PopupPosition;
use hepatis_core::source;
use hepatis_core::{Effect, History, Settings, Store};
use hepatis_macos::{
    alert, desktop, editor, hooks, keytap, paste, pasteboard, status, system, text, vision,
};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::hotkey;
use crate::images::{Icons, Images, Symbols};
use crate::popup::{self, Popup};
use crate::settings::SettingsView;
use crate::toast::KeptNote;

const ABOUT_URL: &str = "https://github.com/Corporis/hepatis";

enum Command {
    /// A system-wide shortcut, by its id.
    Hotkey(u32),
    TrayClick,
    /// ⌘C went down anywhere, at this time.
    CopyKey(i64),
}

/// How often waiting hooks are looked at, and the ⌘C watch is set right.
const TICK: Duration = Duration::from_secs(5);
/// After ⌘C, how long to wait for the copy to reach the pasteboard.
const COPY_WAIT: Duration = Duration::from_millis(50);
const COPY_WAIT_STEPS: u32 = 16;

/// The system-wide shortcuts registered now, to tell them apart and take
/// them back when they change.
#[derive(Default)]
struct Bound {
    popup: Option<HotKey>,
    keep: Option<HotKey>,
    /// ⌘Z, only while "Kept" shows.
    undo: Option<HotKey>,
}

pub struct Shell {
    pub app: hepatis_core::App,
    pub metrics: Metrics,
    pub accent: Option<(f32, f32, f32)>,
    popup: Option<WindowHandle<Popup>>,
    /// The clear alert is up; the popup stays although it lost the keyboard.
    pub confirming: bool,
    settings_path: PathBuf,
    change_count: i64,
    /// None only while drawing snapshots, off screen.
    tray: Option<TrayIcon>,
    hotkeys: Option<GlobalHotKeyManager>,
    bound: Bound,
    settings: Option<WindowHandle<SettingsView>>,
    /// The "Kept" note, and the keep it shows.
    kept_note: Option<(WindowHandle<KeptNote>, u64)>,
    /// None only while drawing snapshots.
    commands: Option<async_channel::Sender<Command>>,
    watching_copy: bool,
    hooks_running: bool,
    pub hook_folder: PathBuf,
    pub images: Images,
    pub icons: Icons,
    pub symbols: Symbols,
    /// The item whose Source is opened in the preview.
    pub source_open: Option<i64>,
}
impl Global for Shell {}

/// A Shell with no menu bar icon, no shortcut and nothing polled: for
/// drawing snapshots off screen over a sample history (snapshot.rs).
#[cfg(feature = "snapshot")]
pub(crate) fn headless(app: hepatis_core::App, dir: &std::path::Path) -> Shell {
    Shell {
        app,
        metrics: Metrics::for_macos(desktop::os_major()),
        accent: None,
        popup: None,
        confirming: false,
        settings_path: dir.join("settings.toml"),
        change_count: 0,
        tray: None,
        hotkeys: None,
        bound: Bound::default(),
        settings: None,
        kept_note: None,
        commands: None,
        watching_copy: false,
        hooks_running: false,
        hook_folder: dir.join("hooks"),
        images: Images::default(),
        icons: Icons::default(),
        symbols: Symbols::default(),
        source_open: None,
    }
}

/// What snapshot.rs does to a headless Shell, through the core as the app does.
#[cfg(feature = "snapshot")]
pub(crate) mod drive {
    use gpui::App;
    use hepatis_core::item::Reading;

    use super::shell;

    /// As the shortcut opens the popup, and it opened.
    pub fn open(cx: &mut App) {
        let app = &mut shell(cx).app;
        let _ = app.hotkey_pressed();
        let _ = app.opened();
    }

    pub fn close(cx: &mut App) {
        shell(cx).app.closed();
        shell(cx).source_open = None;
    }

    pub fn set_query(cx: &mut App, query: &str) {
        let _ = shell(cx).app.set_query(query);
    }

    /// A key of the popup, as the core takes it from the popup's own handler.
    pub fn key(cx: &mut App, key: hepatis_core::keys::Key, mods: hepatis_core::keys::Mods) {
        let _ = shell(cx).app.key_down(key, mods);
    }

    pub fn open_source_of_selected(cx: &mut App) {
        let shell = shell(cx);
        shell.source_open = shell.app.selected_item();
    }

    pub fn copied(cx: &mut App, reading: &Reading<'_>, app: &str, count: i64, now: i64) {
        let _ = shell(cx).app.copied(reading, Some(app.into()), count, now);
    }

    /// Pins the item whose title starts with `text`.
    pub fn pin(cx: &mut App, text: &str) {
        let app = &mut shell(cx).app;
        let id =
            app.rows().iter().find(|row| row.item.title.starts_with(text)).map(|row| row.item.id);
        if let Some(id) = id {
            let _ = app.history.toggle_pin(id, &mut app.settings, &mut |_| 0);
        }
    }

    /// The item whose title starts with `text`.
    pub fn kept_note(cx: &mut App, text: &str) -> Option<i64> {
        let app = &shell(cx).app;
        app.rows().iter().find(|row| row.item.title.starts_with(text)).map(|row| row.item.id)
    }

    /// Keeps the item whose title starts with `text` for the hook "cerebri":
    /// `done` as it went, otherwise as one that asked to be tried again.
    pub fn keep(cx: &mut App, text: &str, done: bool) {
        use hepatis_core::keep::Outcome;
        let Some(id) = kept_note(cx, text) else { return };
        let history = &mut shell(cx).app.history;
        let now = 1_797_600_000_000;
        let _ = history.set_kept(id, now);
        let title = history.get(id).map(|item| item.title.clone()).unwrap_or_default();
        let store = history.store_mut();
        if let Ok(run) = store.add_run("cerebri", &title, b"{}", now) {
            let outcome = if done { Outcome::Done } else { Outcome::Retry };
            let _ = store.finish_run(run, &outcome, now);
        }
    }

    /// Every image in the list has been read.
    pub fn images_ready(cx: &mut App) -> bool {
        let shell = shell(cx);
        shell
            .app
            .rows()
            .iter()
            .filter(|row| row.item.has_image())
            .all(|row| shell.images.ready(row.item.id).is_some())
    }
}

fn shell(cx: &mut App) -> &mut Shell {
    cx.global_mut::<Shell>()
}

/// `~/Library/Application Support/dev.corporis.hepatis`.
fn data_dir() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    home.join("Library/Application Support").join(hepatis_macos::BUNDLE_ID)
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

pub fn run() {
    // The interface speaks the first of the user's languages it knows.
    let languages = desktop::preferred_languages();
    l10n::choose(languages.iter().map(String::as_str));
    let dir = data_dir();
    if let Err(error) = std::fs::create_dir_all(&dir) {
        eprintln!("hepatis: cannot create {}: {error}", dir.display());
        std::process::exit(1);
    }
    let settings_path = dir.join("settings.toml");
    let mut settings = std::fs::read_to_string(&settings_path)
        .ok()
        .and_then(|text| {
            Settings::from_toml(&text)
                .inspect_err(|error| eprintln!("hepatis: settings.toml ignored: {error}"))
                .ok()
        })
        .unwrap_or_default();
    settings.clamp();
    let history =
        Store::open(&dir.join("history.db")).and_then(|store| History::load(store, &mut settings));
    let history = match history {
        Ok(history) => history,
        Err(error) => {
            eprintln!("hepatis: cannot open the history: {error}");
            std::process::exit(1);
        }
    };
    // Which free key a new pin gets is left to chance, as in Maccy.
    let pick = Box::new(|n: usize| now_ms() as usize % n.max(1));
    let app = hepatis_core::App::new(history, settings, pick);

    let (commands, receiver) = async_channel::unbounded();
    gpui_platform::application().with_assets(popup::Assets).run(move |cx| {
        cx.set_activation_policy(ActivationPolicy::Accessory);
        let tray = match tray(commands.clone()) {
            Ok(tray) => tray,
            Err(error) => {
                eprintln!("hepatis: cannot add the menu bar icon: {error}");
                cx.quit();
                return;
            }
        };
        let (hotkeys, bound) = register_hotkeys(&app.settings, commands.clone());
        cx.set_global(Shell {
            app,
            metrics: Metrics::for_macos(desktop::os_major()),
            accent: desktop::accent(),
            popup: None,
            confirming: false,
            settings_path,
            // What is on the pasteboard at launch is not recorded.
            change_count: pasteboard::change_count(),
            tray: Some(tray),
            hotkeys,
            bound,
            settings: None,
            kept_note: None,
            commands: Some(commands.clone()),
            watching_copy: false,
            hooks_running: false,
            hook_folder: hooks::folder(),
            images: Images::default(),
            icons: Icons::default(),
            symbols: Symbols::default(),
            source_open: None,
        });
        update_tray(cx);
        // macOS asks for Input Monitoring once; System Settings decides after.
        if shell(cx).app.settings.keep_on_double_copy && !keytap::allowed() {
            keytap::ask();
        }
        sync_copy_watch(cx);

        cx.spawn(async move |cx| {
            while let Ok(command) = receiver.recv().await {
                cx.update(|cx| {
                    let effects = match command {
                        Command::Hotkey(id) => hotkey_command(id, cx),
                        Command::TrayClick => shell(cx).app.status_item_clicked(desktop::mods()),
                        Command::CopyKey(at) => shell(cx).app.copy_key_pressed(at),
                    };
                    perform(effects, cx);
                });
            }
        })
        .detach();

        cx.spawn(async move |cx| {
            loop {
                cx.update(|cx| {
                    sync_copy_watch(cx);
                    run_due_hooks(cx);
                });
                cx.background_executor().timer(TICK).await;
            }
        })
        .detach();

        cx.spawn(async move |cx| {
            loop {
                let interval = cx.update(|cx| shell(cx).app.settings.clipboard_check_interval);
                cx.background_executor().timer(Duration::from_secs_f64(interval)).await;
                cx.update(poll);
            }
        })
        .detach();
    });
}

/// With the popup open the shortcut is one more key of the popup: it
/// closes, or cycles while its modifiers are still held.
fn hotkey_pressed(cx: &mut App) -> Vec<Effect> {
    let shell = shell(cx);
    if shell.popup.is_none() {
        return shell.app.hotkey_pressed();
    }
    let shortcut = shell.app.settings.popup_shortcut;
    shell.app.key_down(shortcut.key, shortcut.mods).unwrap_or_default()
}

/// Which shortcut was pressed: the popup's, keep, or ⌘Z after a keep.
fn hotkey_command(id: u32, cx: &mut App) -> Vec<Effect> {
    let is = |key: Option<HotKey>| key.is_some_and(|key| key.id() == id);
    let bound = &shell(cx).bound;
    let (popup, keep, undo) = (is(bound.popup), is(bound.keep), is(bound.undo));
    if popup {
        hotkey_pressed(cx)
    } else if keep {
        shell(cx).app.keep_shortcut_pressed(now_ms())
    } else if undo {
        shell(cx).app.undo_keep()
    } else {
        Vec::new()
    }
}

fn register_hotkeys(
    settings: &Settings,
    commands: async_channel::Sender<Command>,
) -> (Option<GlobalHotKeyManager>, Bound) {
    let manager = GlobalHotKeyManager::new()
        .inspect_err(|error| eprintln!("hepatis: no system-wide shortcut: {error}"))
        .ok();
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        if event.state() == HotKeyState::Pressed {
            let _ = commands.try_send(Command::Hotkey(event.id()));
        }
    }));
    let bound = Bound {
        popup: manager.as_ref().and_then(|m| bind(m, settings.popup_shortcut)),
        keep: manager.as_ref().and_then(|m| bind(m, settings.keep_shortcut)),
        undo: None,
    };
    (manager, bound)
}

fn bind(manager: &GlobalHotKeyManager, shortcut: Shortcut) -> Option<HotKey> {
    let Some(key) = hotkey::global(shortcut) else {
        eprintln!("hepatis: {shortcut} cannot be a system-wide shortcut");
        return None;
    };
    register(manager, key, &shortcut.to_string())
}

fn register(manager: &GlobalHotKeyManager, key: HotKey, name: &str) -> Option<HotKey> {
    manager
        .register(key)
        .inspect_err(|error| eprintln!("hepatis: cannot register {name}: {error}"))
        .ok()
        .map(|()| key)
}

/// The popup or keep shortcut was changed in the settings.
fn rebind(cx: &mut App) {
    let shell = shell(cx);
    let Some(manager) = &shell.hotkeys else { return };
    for old in [shell.bound.popup.take(), shell.bound.keep.take()].into_iter().flatten() {
        let _ = manager.unregister(old);
    }
    shell.bound.popup = bind(manager, shell.app.settings.popup_shortcut);
    shell.bound.keep = bind(manager, shell.app.settings.keep_shortcut);
}

/// ⌘Z takes a keep back, system-wide, only while "Kept" shows.
fn bind_undo(cx: &mut App, on: bool) {
    let shell = shell(cx);
    let Some(manager) = &shell.hotkeys else { return };
    match (on, shell.bound.undo) {
        (true, None) => {
            let key = HotKey::new(Some(Modifiers::META), Code::KeyZ);
            shell.bound.undo = register(manager, key, "⌘Z");
        }
        (false, Some(key)) => {
            let _ = manager.unregister(key);
            shell.bound.undo = None;
        }
        _ => {}
    }
}

/// Changes the settings as the settings window asks, and lets the
/// history, the shortcut, the icon and the file follow.
pub fn change_settings(cx: &mut App, change: impl FnOnce(&mut Settings)) {
    let mut new = shell(cx).app.settings.clone();
    change(&mut new);
    let effects = shell(cx).app.apply_settings(new);
    perform(effects, cx);
    sync_copy_watch(cx);
}

fn open_settings(cx: &mut App) {
    if let Some(window) = shell(cx).settings
        && window.update(cx, |_, window, _| window.activate_window()).is_ok()
    {
        cx.activate(true);
        return;
    }
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(crate::settings::WIDTH), px(crate::settings::HEIGHT)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions { title: Some("Hepatis".into()), ..Default::default() }),
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    };
    match cx.open_window(options, |window, cx| cx.new(|cx| SettingsView::new(window, cx))) {
        Ok(window) => {
            shell(cx).settings = Some(window);
            // An accessory app is not brought forward by its own window.
            cx.activate(true);
        }
        Err(error) => eprintln!("hepatis: cannot open the settings: {error}"),
    }
}

fn tray(commands: async_channel::Sender<Command>) -> Result<TrayIcon, Box<dyn std::error::Error>> {
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            let _ = commands.try_send(Command::TrayClick);
        }
    }));
    Ok(TrayIconBuilder::new().with_tooltip("Hepatis").build()?)
}

/// The icon dims while recording is off; the latest copy can stand beside it.
fn update_tray(cx: &mut App) {
    let shell = shell(cx);
    let settings = &shell.app.settings;
    let title = settings.show_recent_copy_in_menu_bar.then(|| shell.app.history.menu_bar_text());
    let Some(tray) = &shell.tray else { return };
    tray.set_title(title.filter(|title| !title.is_empty()));
    let _ = tray.set_visible(settings.show_in_status_bar);
    let paused = settings.recording_disabled();
    if let Some(item) = status_item(tray) {
        status::set(item, settings.menu_icon, paused);
    }
}

/// The NSStatusItem behind the menu bar icon.
fn status_item(tray: &TrayIcon) -> Option<NonNull<c_void>> {
    let item = tray.ns_status_item()?;
    NonNull::new(&*item as *const _ as *mut c_void)
}

/// The sounds of Maccy's notifications are its own; these are the
/// system's nearest.
mod sounds {
    /// Something was put on the pasteboard from the popup.
    pub const KNOCK: &str = "Tink";
    /// A new item was recorded.
    pub const WRITE: &str = "Pop";
}

/// Reads the text in a new image off the main thread and makes it the
/// item's title, so that the image can be searched for, as in Maccy.
fn recognize(id: i64, cx: &mut App) {
    let history = &shell(cx).app.history;
    let Some(kind) = history.get(id).and_then(|i| i.image_kind()).map(str::to_string) else {
        return;
    };
    let Ok(Some(bytes)) = history.data(id, &kind) else { return };
    let reading = cx.background_executor().spawn(async move { vision::recognize(&bytes) });
    cx.spawn(async move |cx| {
        let Some(text) = reading.await.filter(|text| !text.is_empty()) else { return };
        cx.update(|cx| {
            let app = &mut shell(cx).app;
            let result = app.history.set_title(id, &text, &app.settings);
            if let Err(error) = result {
                eprintln!("hepatis: {error}");
            }
            refresh(cx);
        });
    })
    .detach();
}

/// Looks for a new copy. macOS has no notification for it.
fn poll(cx: &mut App) {
    let count = pasteboard::change_count();
    let shell = shell(cx);
    if count == shell.change_count {
        return;
    }
    shell.change_count = count;
    let snapshot = pasteboard::snapshot(desktop::front_app());
    let was_paused = shell.app.settings.ignore_events;
    let mut new_image = None;
    if let Decision::Read(wanted) = capture::decide(&snapshot, &mut shell.app.settings) {
        let mut data = pasteboard::read(&wanted);
        // Where it came from, if the copying app said so (HEP-SOURCE-002).
        let said = |kind: &str| data.iter().any(|d| d.kind == kind);
        let archive = !said(pb::CORPORIS_SOURCE)
            && !said(pb::CHROMIUM_SOURCE_URL)
            && snapshot
                .types
                .iter()
                .any(|t| t == pb::SAFARI_WEB_ARCHIVE || t == pb::APPLE_WEB_ARCHIVE);
        let archive_url = if archive { pasteboard::web_archive_url() } else { None };
        if !data.is_empty() {
            data.extend(source::from_pasteboard(&data, archive_url.as_deref(), now_ms()));
        }
        if !data.is_empty() {
            let (rtf, html) = rich_texts(&data);
            let reading =
                Reading { data: &data, rtf_text: rtf.as_deref(), html_text: html.as_deref() };
            match shell.app.copied(&reading, snapshot.source_app, count, now_ms()) {
                Ok(added) if added.is_new => {
                    let title = shell.app.history.get(added.id).map(|i| i.title.clone());
                    system::notify(&title.unwrap_or_default(), sounds::WRITE);
                    new_image = Some(added.id);
                }
                Ok(_) => {}
                Err(Effect::Failed(error)) => eprintln!("hepatis: {error}"),
                Err(_) => {}
            }
        }
    }
    let paused_changed = was_paused != shell.app.settings.ignore_events;
    if paused_changed {
        save_settings(cx);
    }
    if let Some(id) = new_image {
        recognize(id, cx);
    }
    update_tray(cx);
    refresh(cx);
}

/// The plain text of the rich text and HTML, read only when there is no
/// plain text of its own: it is what titles the item, and what a hook gets.
fn rich_texts(data: &[Data]) -> (Option<String>, Option<String>) {
    let has_text = data.iter().any(|d| d.kind == pb::STRING);
    let plain = |kind: &str, read: fn(&[u8]) -> Option<String>| {
        (!has_text)
            .then(|| data.iter().find(|d| d.kind == kind))
            .flatten()
            .and_then(|d| read(&d.bytes))
    };
    (plain(pb::RTF, text::of_rtf), plain(pb::HTML, text::of_html))
}

fn save_settings(cx: &mut App) {
    let shell = shell(cx);
    if let Err(error) = std::fs::write(&shell.settings_path, shell.app.settings.to_toml()) {
        eprintln!("hepatis: cannot save the settings: {error}");
    }
}

/// Redraws the popup and makes it as tall as its list.
pub fn refresh(cx: &mut App) {
    if let Some(popup) = shell(cx).popup {
        let _ = popup.update(cx, |popup, window, cx| {
            popup.fit(window, cx);
            cx.notify();
        });
    }
}

/// Carries out what the core asked for, in order.
pub fn perform(effects: Vec<Effect>, cx: &mut App) {
    for effect in effects {
        match effect {
            Effect::Open(position) => open(position, cx),
            Effect::Close => close(cx),
            Effect::Write { id, remove_formatting } => {
                match shell(cx).app.history.data_to_write(id, remove_formatting) {
                    Ok(data) => {
                        pasteboard::write(&data);
                        let title = shell(cx).app.history.get(id).map(|i| i.title.clone());
                        system::notify(&title.unwrap_or_default(), sounds::KNOCK);
                    }
                    Err(error) => eprintln!("hepatis: {error}"),
                }
            }
            Effect::WriteText(text) => pasteboard::write_text(&text),
            Effect::Paste => press_paste(cx),
            Effect::ClearPasteboard => pasteboard::clear(),
            Effect::Confirm(entry) => confirm(entry, cx),
            Effect::Edit(id) => edit(id, cx),
            Effect::OpenPreferences => {
                close(cx);
                open_settings(cx);
            }
            Effect::HotkeyChanged => rebind(cx),
            Effect::OpenAbout => {
                close(cx);
                cx.open_url(ABOUT_URL);
            }
            Effect::Quit => {
                let last = shell(cx).app.quitting();
                if last.contains(&Effect::ClearPasteboard) {
                    pasteboard::clear();
                }
                save_settings(cx);
                cx.quit();
            }
            Effect::ScrollTo(id) => {
                if let Some(popup) = shell(cx).popup {
                    let _ = popup.update(cx, |popup, _, cx| popup.scroll_to(id, cx));
                }
            }
            Effect::PreviewAfter { token, delay_ms } => {
                cx.spawn(async move |cx| {
                    cx.background_executor().timer(Duration::from_millis(delay_ms as u64)).await;
                    cx.update(|cx| {
                        if shell(cx).app.preview_due(token) {
                            refresh(cx);
                        }
                    });
                })
                .detach();
            }
            Effect::SaveSettings => save_settings(cx),
            Effect::Kept { id, token } => kept(id, token, cx),
            Effect::KeepUndone => hide_kept_note(cx),
            Effect::RunHooks { id, intent } => run_hooks_for(id, intent, cx),
            Effect::CopyThenKeep { since, press } => copy_then_keep(since, press, cx),
            Effect::Failed(error) => eprintln!("hepatis: {error}"),
        }
    }
    update_tray(cx);
    refresh(cx);
}

/// ⌘V goes to the app in front once the popup has let go of the keyboard.
fn press_paste(cx: &mut App) {
    if !paste::is_trusted() {
        paste::ask_to_be_trusted();
        return;
    }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_millis(50)).await;
        paste::press();
    })
    .detach();
}

fn confirm(entry: Entry, cx: &mut App) {
    // Asked from nowhere to show the alert on: nothing is cleared.
    let Some(popup) = shell(cx).popup else { return };
    let Some(view) = popup.read(cx).ok().and_then(|popup| popup.ns_view()) else { return };
    shell(cx).confirming = true;
    let (answer, answered) = async_channel::bounded(1);
    cx.spawn(async move |cx| {
        // A sheet on the popup, shown outside any GPUI update: the popup
        // gives up the keyboard to it at once.
        let text = &CLEAR_CONFIRMATION;
        let texts = alert::Texts {
            message: t(text.message),
            comment: t(text.comment),
            confirm: t(text.confirm),
            cancel: t(text.cancel),
            suppress: t(text.suppress),
        };
        alert::confirm(view, &texts, move |confirmed, suppress| {
            let _ = answer.try_send((confirmed, suppress));
        });
        let (confirmed, suppress) = answered.recv().await.unwrap_or((false, false));
        cx.update(|cx| {
            shell(cx).confirming = false;
            if confirmed {
                let effects = shell(cx).app.confirmed(entry, suppress);
                perform(effects, cx);
            }
        });
    })
    .detach();
}

/// The item editor, a sheet on the popup; Done keeps what changed.
fn edit(id: i64, cx: &mut App) {
    let Some(popup) = shell(cx).popup else { return };
    let Some(view) = popup.read(cx).ok().and_then(|popup| popup.ns_view()) else { return };
    let Some(spec) = shell(cx).app.editor().filter(|editor| editor.id == id) else { return };
    shell(cx).confirming = true;
    let (answer, answered) = async_channel::bounded(1);
    cx.spawn(async move |cx| {
        let pin = spec.pin.as_ref().map(|(pin, keys)| (pin.as_str(), keys.as_slice()));
        let content = match &spec.content {
            EditorContent::Text { text, rich, too_long } => editor::Content::Text {
                text,
                editable: !too_long,
                warning: if *too_long {
                    Some(t("Text contains paragraphs that are too long to edit."))
                } else if *rich {
                    Some(t("Editing will discard all formatting."))
                } else {
                    None
                },
            },
            EditorContent::NotText => {
                editor::Content::NotText(t("Non-editable content (image or file)"))
            }
        };
        let texts = editor::Spec {
            heading: t("Edit item"),
            title_label: t("Title"),
            title: &spec.title,
            title_editable: spec.title_editable,
            key_label: t("Key"),
            pin,
            content_label: t("Content"),
            content,
            done: t("Done"),
            cancel: t("Cancel"),
        };
        editor::open(view, &texts, move |done| {
            let _ = answer.try_send(done);
        });
        let done = answered.recv().await.ok().flatten();
        cx.update(|cx| {
            shell(cx).confirming = false;
            if let Some(done) = done {
                let effects = shell(cx).app.edited(
                    id,
                    Some(&done.title),
                    done.pin.as_deref(),
                    done.text.as_deref(),
                );
                perform(effects, cx);
                refresh(cx);
            }
        });
    })
    .detach();
}

fn open(position: PopupPosition, cx: &mut App) {
    if shell(cx).popup.is_some() {
        return;
    }
    let screens = desktop::screens();
    let Some(main) = screens.first() else { return };
    let main_height = main.frame.height;
    let mouse = desktop::pointer();
    let under_mouse = screens.iter().find(|screen| screen.frame.contains(mouse));
    let shell_ref = shell(cx);
    let settings = &shell_ref.app.settings;
    // Screen 0 is "the active one"; the others count from 1.
    let chosen = match settings.popup_screen {
        0 => under_mouse.or(Some(main)),
        n => screens.get(n - 1).or(Some(main)),
    };
    let around = Surroundings {
        mouse,
        mouse_screen: under_mouse.map(|screen| screen.visible),
        popup_screen: chosen.map(|screen| screen.visible),
        front_window: desktop::front_window(),
        status_item: shell_ref.tray.as_ref().and_then(status_item).and_then(status::frame),
    };
    let size_pt = Size { width: settings.window_size.0, height: popup::height(shell_ref) };
    let origin = layout::origin(position, size_pt, &around, settings);
    // GPUI counts down from the top of the main screen.
    let bounds = Bounds {
        origin: point(px(origin.x as f32), px((main_height - origin.y - size_pt.height) as f32)),
        size: size(px(size_pt.width as f32), px(size_pt.height as f32)),
    };
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: true,
        show: true,
        // A panel that takes the keyboard without activating Hepatis, so
        // the app in front stays in front and gets the paste.
        kind: WindowKind::PopUp,
        is_movable: true,
        is_resizable: true,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Blurred,
        ..Default::default()
    };
    let opened = cx.open_window(options, |window, cx| {
        let view = cx.new(|cx| Popup::new(window, cx));
        window.focus(&view.read(cx).focus_handle(), cx);
        view
    });
    match opened {
        Ok(handle) => {
            let shell = shell(cx);
            shell.popup = Some(handle);
            shell.accent = desktop::accent();
            let mut effects = shell.app.opened();
            // The shortcut's modifiers may be up already; then the next
            // press closes rather than cycles.
            effects.extend(shell.app.mods_changed(desktop::mods()));
            perform(effects, cx);
        }
        Err(error) => eprintln!("hepatis: cannot open the popup: {error}"),
    }
}

pub fn close(cx: &mut App) {
    let shell = shell(cx);
    let Some(popup) = shell.popup.take() else { return };
    shell.app.closed();
    shell.confirming = false;
    let _ = popup.update(cx, |_, window, _| window.remove_window());
}

// Keeping (spec/hooks.md, HEP-KEEP-*; not in Maccy).

/// Sees ⌘C while ⌘C twice keeps and Input Monitoring allows it.
fn sync_copy_watch(cx: &mut App) {
    let shell = shell(cx);
    let wanted = shell.app.settings.keep_on_double_copy;
    if wanted && !shell.watching_copy && keytap::allowed() {
        let Some(commands) = shell.commands.clone() else { return };
        shell.watching_copy = keytap::watch(move || {
            let _ = commands.try_send(Command::CopyKey(now_ms()));
        });
    } else if !wanted && shell.watching_copy {
        keytap::stop();
        shell.watching_copy = false;
    }
}

/// Whether ⌘C is being seen now, for the settings.
pub fn watching_copy(cx: &App) -> bool {
    cx.global::<Shell>().watching_copy
}

/// Presses ⌘C if asked, waits for the copy to be read, then keeps it.
fn copy_then_keep(since: i64, press: bool, cx: &mut App) {
    if press {
        if !paste::is_trusted() {
            paste::ask_to_be_trusted();
            return;
        }
        paste::press_copy();
    }
    cx.spawn(async move |cx| {
        for _ in 0..COPY_WAIT_STEPS {
            cx.background_executor().timer(COPY_WAIT).await;
            let copied = cx.update(|cx| {
                poll(cx);
                shell(cx).app.history.latest_copied(Some(since)).is_some()
            });
            if copied {
                break;
            }
        }
        cx.update(|cx| {
            let effects = shell(cx).app.keep_copy(since, press);
            perform(effects, cx);
        });
    })
    .detach();
}

/// Shows "Kept" beside the pointer, lets ⌘Z take it back, and lets the
/// keep stand once the time is over.
fn kept(id: i64, token: u64, cx: &mut App) {
    show_kept_note(id, token, cx);
    bind_undo(cx, true);
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_millis(keep::UNDO_MS)).await;
        cx.update(|cx| {
            if shell(cx).kept_note.as_ref().is_some_and(|(_, shown)| *shown == token) {
                hide_kept_note(cx);
            }
            let effects = shell(cx).app.keep_due(token);
            perform(effects, cx);
        });
    })
    .detach();
}

fn show_kept_note(id: i64, token: u64, cx: &mut App) {
    if let Some((note, _)) = shell(cx).kept_note.take() {
        let _ = note.update(cx, |_, window, _| window.remove_window());
    }
    let screens = desktop::screens();
    let Some(main) = screens.first() else { return };
    let main_height = main.frame.height;
    let mouse = desktop::pointer();
    let screen = screens.iter().find(|screen| screen.frame.contains(mouse)).map(|s| s.visible);
    let origin = layout::kept_note_origin(mouse, screen);
    let size_pt = layout::KEPT_NOTE_SIZE;
    let bounds = Bounds {
        origin: point(px(origin.x as f32), px((main_height - origin.y - size_pt.height) as f32)),
        size: size(px(size_pt.width as f32), px(size_pt.height as f32)),
    };
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        // Never the keyboard: the app in front keeps it.
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Blurred,
        ..Default::default()
    };
    match cx.open_window(options, |_, cx| cx.new(|_| KeptNote { id })) {
        Ok(note) => shell(cx).kept_note = Some((note, token)),
        Err(error) => eprintln!("hepatis: cannot show the kept note: {error}"),
    }
}

fn hide_kept_note(cx: &mut App) {
    if let Some((note, _)) = shell(cx).kept_note.take() {
        let _ = note.update(cx, |_, window, _| window.remove_window());
    }
    bind_undo(cx, false);
}

/// The keep stands: marks the item and gives each hook a run of its own,
/// carrying what it sends, then starts them.
fn run_hooks_for(id: i64, intent: Intent, cx: &mut App) {
    let now = now_ms();
    let this = shell(cx);
    let history = &mut this.app.history;
    if let Err(error) = history.set_kept(id, now) {
        eprintln!("hepatis: {error}");
    }
    let Some(item) = history.get(id).cloned() else { return };
    let data = match history.data_to_write(id, false) {
        Ok(data) => data,
        Err(error) => return eprintln!("hepatis: {error}"),
    };
    let (rtf, html) = rich_texts(&data);
    let reading = Reading { data: &data, rtf_text: rtf.as_deref(), html_text: html.as_deref() };
    let payload = keep::payload(&item, &reading, intent, now);
    let title = if item.title.trim().is_empty() { t("Image").to_string() } else { item.title };
    for hook in hooks::list(&this.hook_folder) {
        if let Err(error) = history.store_mut().add_run(&hook, &title, &payload, now) {
            eprintln!("hepatis: {error}");
        }
    }
    run_due_hooks(cx);
}

/// Runs the hook runs whose time has come, one after another, off the main
/// thread; one batch at a time.
pub fn run_due_hooks(cx: &mut App) {
    let this = shell(cx);
    if this.hooks_running {
        return;
    }
    let due = match this.app.history.store_mut().due_runs(now_ms()) {
        Ok(due) if !due.is_empty() => due,
        Ok(_) => return,
        Err(error) => return eprintln!("hepatis: {error}"),
    };
    this.hooks_running = true;
    let folder = this.hook_folder.clone();
    let (sender, results) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let timeout = Duration::from_millis(keep::HOOK_TIMEOUT_MS);
        let outcomes: Vec<(i64, Outcome)> = due
            .into_iter()
            .map(|(run, payload)| {
                let ran = hooks::run(&folder.join(&run.hook), payload, timeout);
                let outcome = if ran.timed_out {
                    Outcome::Retry
                } else {
                    Outcome::of(ran.exited_ok, &ran.stdout, &ran.stderr)
                };
                (run.id, outcome)
            })
            .collect();
        let _ = sender.send_blocking(outcomes);
    });
    cx.spawn(async move |cx| {
        let outcomes = results.recv().await.unwrap_or_default();
        cx.update(|cx| {
            let store = shell(cx).app.history.store_mut();
            for (id, outcome) in outcomes {
                if let Err(error) = store.finish_run(id, &outcome, now_ms()) {
                    eprintln!("hepatis: {error}");
                }
            }
            shell(cx).hooks_running = false;
            refresh(cx);
            refresh_settings(cx);
            run_due_hooks(cx);
        });
    })
    .detach();
}

/// Redraws the settings window, if open: the hooks may have moved on.
pub fn refresh_settings(cx: &mut App) {
    if let Some(window) = shell(cx).settings {
        let _ = window.update(cx, |_, _, cx| cx.notify());
    }
}
