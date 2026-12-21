//! User-installed hook programs and delivery history.
use gpui::{
    ClickEvent, Context, Div, ParentElement, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder, px,
};
use hepatis_core::l10n::t;
use hepatis_core::settings::Settings;
use hepatis_core::store::{Run, RunState};
use hepatis_macos::{hooks, system};

use super::{Recorder, SettingsView, note, pane, row, separator_line};
use crate::shell::{self, Shell};
use crate::theme::Theme;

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
    pub(super) fn hooks(&self, settings: &Settings, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let shell = cx.global::<Shell>();
        let folder = shell.hook_folder.clone();
        let installed = hooks::list(&folder);
        let runs = shell.app.history.store().runs(RUNS_SHOWN).unwrap_or_default();
        let open_folder =
            Self::button("hook-folder", theme).child(t("Open Folder")).on_click(move |_, _, _| {
                system::open_url(&format!("file://{}", folder.to_string_lossy()))
            });

        let phases = hepatis_core::hook::Phase::ALL.map(|phase| {
            let scripts =
                installed.iter().filter(|name| phase.matches(name)).cloned().collect::<Vec<_>>();
            let label = if scripts.is_empty() {
                t("No hooks yet.").to_string()
            } else {
                scripts.join(", ")
            };
            row(phase.name(), div().w(px(COLUMN_WIDTH)).child(label))
        });
        pane()
            .child(row("Post-copy shortcut", self.recorder(Recorder::Hooks,"post-copy",settings.post_copy_shortcut,theme,cx)))
            .child(row("",div().w(px(COLUMN_WIDTH)).child(note("Only this shortcut runs post-copy on the current clipboard.",theme))))
            .child(separator_line(theme))
            .children(phases)
            .child(row("",div().w(px(COLUMN_WIDTH)).flex().flex_col().items_start().gap_2().child(open_folder)
                .child(note("Add executable scripts named by phase, e.g. pre-paste.check. Scripts run in filename order.",theme))))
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
