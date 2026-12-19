//! Settings › Keep (spec/hooks.md, HEP-KEEP-*; not in Maccy): how a copy is
//! kept, the hooks that get it, and how their latest runs went.

use gpui::{
    ClickEvent, Context, Div, InteractiveElement, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};
use hepatis_core::l10n::t;
use hepatis_core::settings::Settings;
use hepatis_core::store::{Run, RunState};
use hepatis_macos::{hooks, keytap, system};

use super::{Recorder, SettingsView, note, pane, row, separator_line};
use crate::shell::{self, Shell};
use crate::theme::Theme;

/// System Settings › Privacy & Security › Input Monitoring.
const INPUT_MONITORING_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent";
/// The width of the controls beside the labels.
const COLUMN_WIDTH: f32 = 340.0;
/// How many runs the pane lists.
const RUNS_SHOWN: usize = 8;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

impl SettingsView {
    pub(super) fn keep(&self, settings: &Settings, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let shell = cx.global::<Shell>();
        let folder = shell.hook_folder.clone();
        let installed = hooks::list(&folder);
        let runs = shell.app.history.store().runs(RUNS_SHOWN).unwrap_or_default();
        let watching = shell::watching_copy(cx);

        let double = Self::checkbox(
            "double-copy",
            "Keep with ⌘C pressed twice",
            settings.keep_on_double_copy,
            |s| s.keep_on_double_copy = !s.keep_on_double_copy,
            theme,
            cx,
        );
        let permission = (settings.keep_on_double_copy && !watching).then(|| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(note(
                    "Hepatis needs Input Monitoring to see ⌘C. It looks at ⌘C and nothing else.",
                    theme,
                ))
                .child(link("input-monitoring", "Open Input Monitoring", theme).on_click(
                    |_, _, _| {
                        keytap::ask();
                        system::open_url(INPUT_MONITORING_URL);
                    },
                ))
        });

        let hook_list = if installed.is_empty() {
            div().child(note("No hooks yet.", theme))
        } else {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .children(installed.iter().map(|name| div().child(name.clone())))
        };
        let open_folder =
            Self::button("hook-folder", theme).child(t("Open Folder")).on_click(move |_, _, _| {
                system::open_url(&format!("file://{}", folder.to_string_lossy()))
            });

        pane()
            .child(row(
                "Keep:",
                self.recorder(Recorder::Keep, "keep", settings.keep_shortcut, theme, cx),
            ))
            .child(row(
                "In the popup:",
                self.recorder(Recorder::KeepItem, "keep-item", settings.keep_item_shortcut, theme, cx),
            ))
            .child(row(
                "",
                div().w(px(COLUMN_WIDTH)).flex().flex_col().gap_1().child(double).children(permission).child(note(
                    "Copy and keep with the shortcut, or press ⌘C twice. For 3 seconds, ⌘Z takes it back.",
                    theme,
                )),
            ))
            .child(separator_line(theme))
            .child(row(
                "Hooks:",
                div()
                    .w(px(COLUMN_WIDTH))
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap_2()
                    .child(hook_list)
                    .child(open_folder)
                    .child(note(
                    "Each program in this folder gets every kept copy. Other apps put theirs here when you connect them.",
                    theme,
                )),
            ))
            .when(!runs.is_empty(), |pane| {
                pane.child(row("Recent:", self.runs(&runs, theme, cx)))
            })
    }

    fn runs(&self, runs: &[Run], theme: &Theme, cx: &mut Context<Self>) -> Div {
        let lines = runs.iter().map(|run| {
            let id = run.id;
            let state = match run.state {
                RunState::Done => t("Done").to_string(),
                RunState::Waiting if run.attempts == 0 => t("Waiting").to_string(),
                RunState::Waiting => t("Will try again").to_string(),
                RunState::Failed => match run.message.as_deref().filter(|m| !m.is_empty()) {
                    Some(message) => format!("{}: {message}", t("Failed")),
                    None => t("Failed").to_string(),
                },
            };
            let color =
                if run.state == RunState::Failed { theme.accent } else { theme.secondary.into() };
            let open = run.state != RunState::Done;
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().truncate().child(run.title.clone()))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(11.0))
                                .text_color(color)
                                .child(format!("{} · {state}", run.hook)),
                        ),
                )
                .when(open, |line| {
                    line.child(
                        Self::button(("retry-run", id as usize), theme).child(t("Retry")).on_click(
                            cx.listener(move |_, _: &ClickEvent, _, cx| {
                                let store = cx.global_mut::<Shell>().app.history.store_mut();
                                if let Err(error) = store.retry_run(id, now_ms()) {
                                    eprintln!("hepatis: {error}");
                                }
                                shell::run_due_hooks(cx);
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        Self::button(("discard-run", id as usize), theme)
                            .child(t("Discard"))
                            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                                let store = cx.global_mut::<Shell>().app.history.store_mut();
                                if let Err(error) = store.discard_run(id) {
                                    eprintln!("hepatis: {error}");
                                }
                                cx.notify();
                            })),
                    )
                })
        });
        div().w(px(COLUMN_WIDTH)).flex().flex_col().gap_2().children(lines)
    }
}

fn link(id: &'static str, label: &'static str, theme: &Theme) -> Stateful<Div> {
    div().id(id).text_color(theme.accent).cursor_pointer().child(t(label))
}
