//! Hepatis drawn off screen to PNGs, for agents to look at and for the README:
//! `cargo run -p hepatis --features snapshot -- --snapshot <dir>`, or all of
//! it with `python3 scripts/readme_media.py`.
//!
//! A sample history in a temporary folder stands for yours: copies of text, a
//! link, a command, a colour and a chart, some saying where they came from.
//! The popup draws it as it would, and its keys are pressed as a person
//! presses them. The pasteboard, the menu bar and your history are never
//! touched. On the main thread, as the Mac platform must be.

use std::{error::Error, path::Path, sync::Arc, time::Duration};

use gpui::{
    AnyWindowHandle, AppContext, Context, HeadlessAppContext, IntoElement, ParentElement, Render,
    Styled, Window, div, px, rgb, size,
};
use hepatis_core::item::{Data, Reading};
use hepatis_core::keys::{Key, Mods};
use hepatis_core::pasteboard as pb;
use hepatis_core::{History, Settings, Store};

use crate::shell::{self, drive};
use crate::{popup, settings::SettingsView};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Copies, oldest first: what was copied, in which app, and where from.
const COPIES: [(&str, &str, Option<&str>); 7] = [
    ("Meeting moved to Thursday 15:00, room 2.14", "com.apple.mail", None),
    ("#7FD6F5", "com.apple.Preview", None),
    ("https://pubs.example.org/doi/10.5555/ion-transport", "com.apple.Safari", None),
    ("cargo run -p oculi --features snapshot -- --snapshot docs/media", "com.apple.Terminal", None),
    ("下周组会讲聚合物电解质的离子输运", "com.apple.Notes", None),
    (
        "Salts that loosen those contacts raise the conductivity tenfold at room temperature.",
        "com.google.Chrome",
        Some("https://pubs.example.org/doi/10.5555/ion-transport"),
    ),
    ("lin@lab.example", "com.apple.mail", None),
];

pub fn draw(out: &Path) -> Result<()> {
    std::fs::create_dir_all(out)?;
    let dir = tempfile_dir()?;
    let mut settings = Settings::default();
    settings.clamp();
    let history = History::load(Store::open(&dir.join("history.db"))?, &mut settings)?;
    let app = hepatis_core::App::new(history, settings, Box::new(|_| 0));

    let platform = gpui_platform::current_platform(true);
    let mut cx = HeadlessAppContext::with_platform(
        platform.text_system(),
        Arc::new(popup::Assets),
        gpui_platform::current_headless_renderer,
    );
    let chart = chart_png(&mut cx)?;
    cx.update(|cx| cx.set_global(shell::headless(app, &dir)));
    fill(&mut cx, &chart);

    // The popup, as the shortcut opens it.
    cx.update(drive::open);
    let popup = open_popup(&mut cx, false)?;
    capture(&mut cx, popup)?.save(out.join("popup.png"))?;
    close(&mut cx, popup);
    cx.update(drive::close);

    // Typing filters as it goes.
    cx.update(drive::open);
    cx.update(|cx| drive::set_query(cx, "th"));
    let popup = open_popup(&mut cx, false)?;
    capture(&mut cx, popup)?.save(out.join("search.png"))?;
    close(&mut cx, popup);
    cx.update(drive::close);
    cx.update(|cx| drive::set_query(cx, ""));

    // The chart, previewed, with where it came from opened.
    cx.update(drive::open);
    cx.update(|cx| drive::key(cx, Key::Down, Mods::default()));
    cx.update(|cx| drive::key(cx, Key::Space, Mods::CONTROL));
    cx.update(drive::open_source_of_selected);
    let popup = open_popup(&mut cx, true)?;
    capture(&mut cx, popup)?.save(out.join("preview.png"))?;
    close(&mut cx, popup);
    cx.update(drive::close);

    let settings = cx.open_window(size(px(680.0), px(560.0)), |window, cx| {
        cx.new(|cx| SettingsView::new(window, cx))
    })?;
    capture(&mut cx, settings.into())?.save(out.join("settings.png"))?;
    close(&mut cx, settings.into());

    // Keeping: a kept copy, its note, and Settings › Keep with a hook that
    // took one and waits to take the other.
    keep_sample(&mut cx, &dir)?;
    let note = cx.update(|cx| drive::kept_note(cx, "Salts that loosen"));
    let size_pt = hepatis_core::layout::KEPT_NOTE_SIZE;
    let note = cx
        .open_window(size(px(size_pt.width as f32), px(size_pt.height as f32)), |_, cx| {
            cx.new(|_| crate::toast::KeptNote { id: note.unwrap_or_default() })
        })?;
    capture(&mut cx, note.into())?.save(out.join("kept.png"))?;
    close(&mut cx, note.into());
    let keep = cx.open_window(size(px(680.0), px(560.0)), |window, cx| {
        cx.new(|cx| SettingsView::new(window, cx).on_keep_pane())
    })?;
    capture(&mut cx, keep.into())?.save(out.join("settings-keep.png"))?;
    close(&mut cx, keep.into());

    std::fs::remove_dir_all(&dir).ok();
    println!("snapshots in {}", out.display());
    Ok(())
}

/// A hook named "cerebri" in the snapshot's own folder, and two kept copies.
fn keep_sample(cx: &mut HeadlessAppContext, dir: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let hooks = dir.join("hooks");
    std::fs::create_dir_all(&hooks)?;
    let hook = hooks.join("cerebri");
    std::fs::write(&hook, "#!/bin/sh\nexit 0\n")?;
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755))?;
    cx.update(|cx| {
        drive::keep(cx, "Meeting moved", true);
        drive::keep(cx, "Salts that loosen", false);
    });
    Ok(())
}

fn tempfile_dir() -> Result<std::path::PathBuf> {
    let dir = std::env::temp_dir().join(format!("hepatis-snapshot-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// The sample copies, a second apart; the chart second to last, from Oculi.
fn fill(cx: &mut HeadlessAppContext, chart: &[u8]) {
    let start = 1_797_590_000_000_i64;
    let source = r#"{"client":"oculi","captured_at":"2026-12-18T12:00:00+01:00","application":"Google Chrome","window_title":"Ion transport in polymer electrolytes","url":"https://pubs.example.org/doi/10.5555/ion-transport","observed_by":{"url":"app_script"}}"#;
    let mut copies: Vec<(Vec<Data>, &str)> = COPIES
        .iter()
        .map(|(text, app, from)| {
            let mut data = vec![Data::new(pb::STRING, *text)];
            if let Some(url) = from {
                data.push(Data::new(pb::CHROMIUM_SOURCE_URL, *url));
            }
            (data, *app)
        })
        .collect();
    copies.insert(
        COPIES.len() - 1,
        (
            vec![Data::new(pb::PNG, chart.to_vec()), Data::new(pb::CORPORIS_SOURCE, source)],
            "com.google.Chrome",
        ),
    );
    cx.update(|cx| {
        for (i, (mut data, app)) in copies.into_iter().enumerate() {
            let now = start + i as i64 * 1000;
            data.extend(hepatis_core::source::from_pasteboard(&data, None, now));
            drive::copied(cx, &Reading::plain(&data), app, i as i64 + 1, now);
        }
        drive::pin(cx, "cargo run");
    });
}

fn open_popup(cx: &mut HeadlessAppContext, with_preview: bool) -> Result<AnyWindowHandle> {
    let (width, height, extra) = cx.update(|cx| {
        let shell = cx.global::<shell::Shell>();
        let settings = &shell.app.settings;
        (settings.window_size.0, popup::height(shell), settings.preview_width)
    });
    let width = width + if with_preview { extra } else { 0.0 };
    let window = cx.open_window(size(px(width as f32), px(height as f32)), |window, cx| {
        let popup = cx.new(|cx| popup::Popup::new(window, cx));
        cx.new(|_| Desk { popup })
    })?;
    // Thumbnails and the preview's image are read off the main thread.
    for _ in 0..50 {
        cx.run_until_parked();
        if cx.update(drive::images_ready) {
            break;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    Ok(window.into())
}

fn capture(cx: &mut HeadlessAppContext, window: AnyWindowHandle) -> Result<image::RgbaImage> {
    for _ in 0..3 {
        cx.run_until_parked();
        let _ = cx.update_window(window, |_, window, _| window.refresh());
    }
    Ok(cx.capture_screenshot(window)?)
}

fn close(cx: &mut HeadlessAppContext, window: AnyWindowHandle) {
    let _ = cx.update_window(window, |_, window, _| window.remove_window());
}

/// A small chart, drawn the same way, to copy as an image.
fn chart_png(cx: &mut HeadlessAppContext) -> Result<Vec<u8>> {
    let window = cx.open_window(size(px(420.0), px(260.0)), |_, cx| cx.new(|_| Chart))?;
    let image = capture(cx, window.into())?;
    close(cx, window.into());
    let mut png = std::io::Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png)?;
    Ok(png.into_inner())
}

/// A light wallpaper behind the popup. On screen its see-through background
/// shows the desktop; off screen there is none, so this stands for it.
struct Desk {
    popup: gpui::Entity<popup::Popup>,
}

impl Render for Desk {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(gpui::linear_gradient(
                135.0,
                gpui::linear_color_stop(rgb(0xd9ecfb), 0.0),
                gpui::linear_color_stop(rgb(0xeadffb), 1.0),
            ))
            .child(self.popup.clone())
    }
}

struct Chart;

impl Render for Chart {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let bars: [(f32, u32); 6] = [
            (0.22, 0x7fd6f5),
            (0.34, 0x8fb5ff),
            (0.47, 0xa58cff),
            (0.88, 0xf17bb4),
            (0.61, 0xff9e6b),
            (0.40, 0xffc36b),
        ];
        div()
            .size_full()
            .bg(rgb(0xffffff))
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(rgb(0x5b6170))
                    .child("Figure 2. Conductivity at 298 K"),
            )
            .child(
                div()
                    .flex_1()
                    .border_l_1()
                    .border_b_1()
                    .border_color(rgb(0xb8bdc7))
                    .flex()
                    .items_end()
                    .gap(px(14.0))
                    .px(px(14.0))
                    .children(bars.iter().map(|&(share, color)| {
                        div().w(px(40.0)).h(px(170.0 * share)).rounded_t(px(5.0)).bg(rgb(color))
                    })),
            )
    }
}
