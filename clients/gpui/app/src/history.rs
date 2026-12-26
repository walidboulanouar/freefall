//! Exact 780×520 macOS History window ported 1:1 from
//! `app/Sources/FreefallApp/HistoryView.swift`.
//!
//! Includes 230pt search + Today/Yesterday/Earlier grouped sidebar, full detail
//! pane, 6-clock breakdown bars (`See`, `Send`, `Think`, `Act`, `App`, `Check`),
//! amber diagonal `Hatch` for user wait time (`Waited for you`), and
//! `Replay in Dry-run` + `Copy log` actions.

use gpui::{
    ClipboardItem, Context, Entity, FocusHandle, Focusable, FontWeight, Hsla, InteractiveElement,
    IntoElement, KeyDownEvent, LineCap, ParentElement, PathBuilder, PathStyle, Render,
    StatefulInteractiveElement, StrokeOptions, Styled, Window, canvas, div, point, px,
};

use crate::components::{
    format_ago, format_duration, render_secondary_button, render_step_glyph,
};
use crate::core_app::{AppCore, ManagedWindowKind, WindowCommand};
use crate::icons::{IconKind, icon};
use crate::popover::{delete_char_at, delete_char_before, insert_str_at_char};
use crate::state::{Step, StepStatus, TaskRecord, now_epoch_secs};
use crate::theme::{InputMode, Palette, radius, typography, window_shadows};

const CLOCK_NAMES: [&str; 6] = ["See", "Send", "Think", "Act", "App", "Check"];

pub struct HistoryWindow {
    core: Entity<AppCore>,
    focus_handle: FocusHandle,
    search: String,
    search_focused: bool,
    cursor_pos: usize,
    selected_id: Option<String>,
    copied_id: Option<String>,
}

impl HistoryWindow {
    pub fn new(core: Entity<AppCore>, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        let first_id = core.read(cx).state.tasks.first().map(|t| t.id.clone());
        cx.observe(&core, |_this, _core, cx| cx.notify()).detach();
        Self {
            core,
            focus_handle,
            search: String::new(),
            search_focused: false,
            cursor_pos: 0,
            selected_id: first_id,
            copied_id: None,
        }
    }

    pub fn select_task(&mut self, id: String, cx: &mut Context<Self>) {
        self.selected_id = Some(id);
        self.copied_id = None;
        cx.notify();
    }

    fn handle_key_down(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ev.keystroke.key == "escape" {
            if self.search_focused && !self.search.is_empty() {
                self.search.clear();
                self.cursor_pos = 0;
                cx.notify();
                return;
            }
            self.core.update(cx, |c, cx| {
                c.queue_window_cmd(WindowCommand::Close(ManagedWindowKind::History), cx);
            });
            window.remove_window();
            return;
        }

        if !self.search_focused {
            return;
        }

        if ev.keystroke.modifiers.control {
            if matches!(ev.keystroke.key.as_str(), "v" | "V") {
                if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
                    let clean: String = text.chars().filter(|c| !c.is_control()).collect();
                    insert_str_at_char(&mut self.search, &mut self.cursor_pos, &clean);
                    cx.notify();
                }
                return;
            }
            if matches!(ev.keystroke.key.as_str(), "u" | "U") {
                self.search.clear();
                self.cursor_pos = 0;
                cx.notify();
                return;
            }
        }

        match ev.keystroke.key.as_str() {
            "backspace" => {
                delete_char_before(&mut self.search, &mut self.cursor_pos);
                cx.notify();
            }
            "delete" => {
                delete_char_at(&mut self.search, self.cursor_pos);
                cx.notify();
            }
            "left" => {
                if self.cursor_pos > 0 {
                    self.cursor_pos -= 1;
                    cx.notify();
                }
            }
            "right" => {
                let len = self.search.chars().count();
                if self.cursor_pos < len {
                    self.cursor_pos += 1;
                    cx.notify();
                }
            }
            _ => {
                if !ev.keystroke.modifiers.control && !ev.keystroke.modifiers.alt {
                    if let Some(ch) = ev
                        .keystroke
                        .key_char
                        .as_deref()
                        .filter(|s| !s.is_empty() && !s.chars().all(|c| c.is_control()))
                    {
                        insert_str_at_char(&mut self.search, &mut self.cursor_pos, ch);
                        cx.notify();
                    }
                }
            }
        }
    }

    fn copy_task_log(&mut self, task: &TaskRecord, cx: &mut Context<Self>) {
        let now = now_epoch_secs();
        let mut out = format!(
            "{}\nState: {} · Mode: {} · Duration: {}\n",
            task.title,
            task.state,
            task.mode,
            format_duration(task.duration(now))
        );
        if !task.notes.is_empty() {
            out.push('\n');
            for n in &task.notes {
                out.push_str(n);
                out.push('\n');
            }
        }
        if !task.steps.is_empty() {
            out.push('\n');
            for (i, st) in task.steps.iter().enumerate() {
                out.push_str(&format!(
                    "{}. [{}] {} — {} ({:.0} ms)\n",
                    i + 1,
                    if st.ok { "ok" } else { "err" },
                    st.line,
                    st.text,
                    st.total_ms()
                ));
            }
        }
        cx.write_to_clipboard(ClipboardItem::new_string(out));
        self.copied_id = Some(task.id.clone());
        cx.notify();
    }
}

impl Focusable for HistoryWindow {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for HistoryWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let core_ref = self.core.read(cx);
        let palette = core_ref.palette(window);
        let time = core_ref.elapsed_secs as f32;
        let tasks = core_ref.state.tasks.clone();
        let now = now_epoch_secs();
        let q = self.search.trim().to_ascii_lowercase();

        let filtered: Vec<&TaskRecord> = tasks
            .iter()
            .filter(|t| {
                q.is_empty()
                    || t.title.to_ascii_lowercase().contains(&q)
                    || t.notes
                        .iter()
                        .any(|n| n.to_ascii_lowercase().contains(&q))
                    || t.steps
                        .iter()
                        .any(|s| s.text.to_ascii_lowercase().contains(&q))
            })
            .collect();

        // Ensure valid selection
        let selected_task: Option<&TaskRecord> = self
            .selected_id
            .as_deref()
            .and_then(|id| filtered.iter().copied().find(|t| t.id == id))
            .or_else(|| filtered.first().copied());

        // Group into Today / Yesterday / Earlier (same 24h day buckets as HistoryView.swift)
        let mut today = Vec::new();
        let mut yesterday = Vec::new();
        let mut earlier = Vec::new();
        for t in &filtered {
            let age = (now - t.started).max(0.0);
            if age < 86_400.0 {
                today.push(*t);
            } else if age < 172_800.0 {
                yesterday.push(*t);
            } else {
                earlier.push(*t);
            }
        }

        // Sidebar search input
        let search_len = self.search.chars().count();
        let caret = self.cursor_pos.min(search_len);
        let search_content = if self.search.is_empty() && !self.search_focused {
            div()
                .text_size(px(typography::CALLOUT))
                .text_color(palette.ink3)
                .child("Search tasks")
        } else if self.search_focused {
            let before: String = self.search.chars().take(caret).collect();
            let after: String = self.search.chars().skip(caret).collect();
            div()
                .flex()
                .flex_row()
                .items_center()
                .text_size(px(typography::CALLOUT))
                .text_color(palette.ink)
                .child(before)
                .child(div().w(px(1.5)).h(px(14.0)).bg(palette.canopy))
                .child(after)
        } else {
            div()
                .text_size(px(typography::CALLOUT))
                .text_color(palette.ink)
                .child(self.search.clone())
        };

        let mut search_bar = div()
            .id("history-search")
            .w_full()
            .h(px(30.0))
            .px(px(8.0))
            .rounded(px(radius::FIELD))
            .bg(palette.surface)
            .border_1()
            .border_color(if self.search_focused {
                palette.canopy
            } else {
                palette.hairline_strong
            })
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .cursor_text()
            .on_click(cx.listener(move |this, _ev, window, cx| {
                this.search_focused = true;
                this.cursor_pos = this.search.chars().count();
                this.focus_handle.focus(window, cx);
                cx.notify();
            }))
            .child(icon(IconKind::Search, 12.0, palette.ink3))
            .child(div().flex_1().overflow_hidden().child(search_content));

        if !self.search.is_empty() {
            search_bar = search_bar.child(
                div()
                    .id("history-search-clear")
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _ev, _w, cx| {
                        this.search.clear();
                        this.cursor_pos = 0;
                        cx.notify();
                    }))
                    .child(icon(IconKind::Xmark, 10.0, palette.ink3)),
            );
        }

        let mut list_col = div()
            .id("history-list-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(10.0));

        let groups: [(&str, Vec<&TaskRecord>); 3] = [
            ("Today", today),
            ("Yesterday", yesterday),
            ("Earlier", earlier),
        ];

        let mut any_shown = false;
        for (g_idx, (heading, items)) in groups.into_iter().enumerate() {
            if items.is_empty() {
                continue;
            }
            any_shown = true;
            let mut grp = div().w_full().flex().flex_col().gap(px(2.0)).child(
                div()
                    .px(px(6.0))
                    .pb(px(2.0))
                    .text_size(px(typography::CAPTION))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.ink3)
                    .child(heading),
            );

            for (r_idx, t) in items.into_iter().enumerate() {
                let is_sel = selected_task.is_some_and(|s| s.id == t.id);
                let tid = t.id.clone();
                let st = task_step_status(&t.state);
                grp = grp.child(
                    div()
                        .id(("hist-row", g_idx * 1000 + r_idx))
                        .w_full()
                        .px(px(8.0))
                        .py(px(7.0))
                        .rounded(px(7.0))
                        .bg(if is_sel {
                            palette.canopy_soft
                        } else {
                            gpui::transparent_black()
                        })
                        .cursor_pointer()
                        .flex()
                        .flex_row()
                        .items_start()
                        .gap(px(8.0))
                        .on_click(cx.listener(move |this, _ev, _w, cx| {
                            this.select_task(tid.clone(), cx);
                        }))
                        .child(div().pt(px(1.0)).child(render_step_glyph(st, time, &palette)))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .w_full()
                                        .truncate()
                                        .text_size(px(12.5))
                                        .font_weight(if is_sel {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::MEDIUM
                                        })
                                        .text_color(palette.ink)
                                        .child(t.title.clone()),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(6.0))
                                        .text_size(px(typography::CAPTION))
                                        .text_color(palette.ink3)
                                        .child(format_ago(t.started, now))
                                        .child("·")
                                        .child(format_duration(t.duration(now))),
                                ),
                        ),
                );
            }
            list_col = list_col.child(grp);
        }

        if !any_shown {
            list_col = list_col.child(
                div()
                    .w_full()
                    .pt(px(32.0))
                    .text_center()
                    .text_size(px(typography::CALLOUT))
                    .text_color(palette.ink3)
                    .child(if self.search.is_empty() {
                        "Tasks you run appear here."
                    } else {
                        "No matching tasks."
                    }),
            );
        }

        let sidebar = div()
            .w(px(230.0))
            .h_full()
            .flex_shrink_0()
            .bg(palette.surface_sunken)
            .border_r_1()
            .border_color(palette.hairline)
            .p(px(10.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(search_bar)
            .child(list_col);

        // Detail pane
        let detail: gpui::AnyElement = if let Some(task) = selected_task {
            let task_clone_replay = task.clone();
            let task_clone_copy = task.clone();
            let this_copy = cx.entity().clone();
            let core_replay = self.core.clone();
            let is_copied = self.copied_id.as_deref() == Some(task.id.as_str());
            let clock_colors = palette.clock_colors();

            let max_step_ms = task
                .steps
                .iter()
                .map(Step::total_ms)
                .fold(500.0_f64, f64::max);

            let header = div()
                .w_full()
                .flex()
                .flex_row()
                .items_start()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(typography::TITLE))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.ink)
                                .child(task.title.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .text_size(px(typography::CALLOUT))
                                .text_color(palette.ink2)
                                .child(capitalize(&task.state))
                                .child("·")
                                .child(task.mode.clone())
                                .child("·")
                                .child(format_duration(task.duration(now)))
                                .child("·")
                                .child(format!("{} ago", format_ago(task.started, now))),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .flex_shrink_0()
                        .child(render_secondary_button(
                            "hist-replay",
                            "Replay in Dry-run",
                            !task.title_is_redacted(),
                            &palette,
                            move |_w, cx| {
                                core_replay.update(cx, |c, cx| {
                                    c.set_mode(InputMode::DryRun, cx);
                                    c.ask(task_clone_replay.title.clone(), true, cx);
                                });
                            },
                        ))
                        .child(render_secondary_button(
                            "hist-copy",
                            if is_copied { "Copied" } else { "Copy log" },
                            true,
                            &palette,
                            move |_w, cx| {
                                this_copy.update(cx, |this, cx| {
                                    this.copy_task_log(&task_clone_copy, cx);
                                });
                            },
                        )),
                );

            let mut detail_col = div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(header);

            // Notes card
            if !task.notes.is_empty() {
                let mut notes_card = div()
                    .w_full()
                    .p(px(12.0))
                    .rounded(px(radius::CARD))
                    .bg(palette.surface_sunken)
                    .flex()
                    .flex_col()
                    .gap(px(6.0));
                for n in &task.notes {
                    notes_card = notes_card.child(
                        div()
                            .text_size(px(typography::BODY))
                            .text_color(palette.ink)
                            .line_height(px(18.0))
                            .child(n.clone()),
                    );
                }
                detail_col = detail_col.child(notes_card);
            }

            // 6-clock legend + amber Waited hatch
            let mut legend = div()
                .w_full()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(12.0));
            for (name, col) in CLOCK_NAMES.iter().zip(clock_colors.iter()) {
                legend = legend.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(5.0))
                        .child(div().w(px(8.0)).h(px(8.0)).rounded(px(2.0)).bg(*col))
                        .child(
                            div()
                                .text_size(px(typography::CAPTION))
                                .text_color(palette.ink2)
                                .child(*name),
                        ),
                );
            }
            legend = legend.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(5.0))
                    .child(render_hatch_swatch(palette.hold))
                    .child(
                        div()
                            .text_size(px(typography::CAPTION))
                            .text_color(palette.ink2)
                            .child("Waited for you"),
                    ),
            );

            detail_col = detail_col.child(legend);

            // Action steps table
            if task.steps.is_empty() {
                detail_col = detail_col.child(
                    div()
                        .p(px(16.0))
                        .rounded(px(radius::CARD))
                        .bg(palette.surface_sunken)
                        .text_size(px(typography::CALLOUT))
                        .text_color(palette.ink3)
                        .child("No step timings recorded for this task."),
                );
            } else {
                let mut steps_card = div()
                    .w_full()
                    .rounded(px(radius::CARD))
                    .border_1()
                    .border_color(palette.hairline)
                    .overflow_hidden()
                    .flex()
                    .flex_col();

                for (idx, st) in task.steps.iter().enumerate() {
                    if idx > 0 {
                        steps_card =
                            steps_card.child(div().w_full().h(px(1.0)).bg(palette.hairline));
                    }
                    let total = st.total_ms();
                    let row = div()
                        .w_full()
                        .px(px(12.0))
                        .py(px(9.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(18.0))
                                .text_size(px(typography::MONO))
                                .text_color(palette.ink3)
                                .child(format!("{}", idx + 1)),
                        )
                        .child(render_step_glyph(st.status, time, &palette))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .w_full()
                                        .truncate()
                                        .text_size(px(typography::BODY))
                                        .text_color(palette.ink)
                                        .child(st.text.clone()),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .truncate()
                                        .text_size(px(typography::MONO))
                                        .text_color(palette.ink3)
                                        .child(st.line.clone()),
                                ),
                        )
                        .child(render_clock_bar(st, max_step_ms, &palette))
                        .child(
                            div()
                                .w(px(44.0))
                                .text_right()
                                .text_size(px(typography::MONO))
                                .text_color(palette.ink2)
                                .child(if total > 0.0 {
                                    format_duration(total / 1000.0)
                                } else {
                                    "—".to_string()
                                }),
                        );
                    steps_card = steps_card.child(row);
                }
                detail_col = detail_col.child(steps_card);
            }

            detail_col.into_any_element()
        } else {
            div()
                .w_full()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(typography::BODY))
                .text_color(palette.ink3)
                .child("Select a task to inspect its steps and timings.")
                .into_any_element()
        };

        let core_close = self.core.clone();
        let titlebar = div()
            .w_full()
            .h(px(36.0))
            .px(px(12.0))
            .bg(palette.surface_sunken)
            .border_b_1()
            .border_color(palette.hairline)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .id("history-close")
                    .w(px(14.0))
                    .h(px(14.0))
                    .rounded_full()
                    .bg(palette.cutaway)
                    .cursor_pointer()
                    .on_click(move |_ev, window, cx| {
                        core_close.update(cx, |c, cx| {
                            c.queue_window_cmd(
                                WindowCommand::Close(ManagedWindowKind::History),
                                cx,
                            );
                        });
                        window.remove_window();
                    }),
            )
            .child(
                div()
                    .text_size(px(typography::HEADLINE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.ink)
                    .child("History"),
            )
            .child(div().w(px(14.0)));

        div()
            .w_full()
            .h_full()
            .p(px(12.0))
            .bg(gpui::transparent_black())
            .child(
                div()
                    .id("history-window-shell")
                    .track_focus(&self.focus_handle)
                    .on_key_down(cx.listener(Self::handle_key_down))
                    .w(px(780.0))
                    .h(px(520.0))
                    .rounded(px(radius::WINDOW))
                    .bg(palette.surface)
                    .border_1()
                    .border_color(palette.hairline_strong)
                    .shadow(window_shadows())
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(titlebar)
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .flex()
                            .flex_row()
                            .child(sidebar)
                            .child(
                                div()
                                    .id("history-detail-scroll")
                                    .w(px(550.0))
                                    .min_w_0()
                                    .flex_1()
                                    .h_full()
                                    .overflow_y_scroll()
                                    .p(px(20.0))
                                    .child(detail),
                            ),
                    ),
            )
    }
}

fn task_step_status(state: &str) -> StepStatus {
    match state {
        "done" => StepStatus::Done,
        "active" => StepStatus::Active,
        "queued" => StepStatus::Waiting,
        _ => StepStatus::Failed,
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => format!("{}{}", f.to_ascii_uppercase(), c.as_str()),
        None => String::new(),
    }
}

/// 8×8 amber diagonal hatch swatch for the "Waited for you" legend item.
fn render_hatch_swatch(color: Hsla) -> impl IntoElement {
    canvas(
        move |_b, _w, _cx| (),
        move |bounds, _, window, _cx| {
            let ox = f32::from(bounds.origin.x);
            let oy = f32::from(bounds.origin.y);
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);

            let mut bg = PathBuilder::fill();
            bg.add_polygon(
                &[
                    point(px(ox), px(oy)),
                    point(px(ox + w), px(oy)),
                    point(px(ox + w), px(oy + h)),
                    point(px(ox), px(oy + h)),
                ],
                true,
            );
            if let Ok(p) = bg.build() {
                window.paint_path(p, color.opacity(0.24));
            }

            let mut lines = PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
                line_width: 1.2,
                line_cap: LineCap::Butt,
                ..Default::default()
            }));
            for d in (-8..=16).step_by(4) {
                let df = d as f32;
                let x0 = (ox + df).clamp(ox, ox + w);
                let y0 = (oy + h - (x0 - (ox + df))).clamp(oy, oy + h);
                let x1 = (ox + df + h).clamp(ox, ox + w);
                let y1 = (oy + h - (x1 - (ox + df))).clamp(oy, oy + h);
                if (x1 - x0).abs() > 0.2 || (y1 - y0).abs() > 0.2 {
                    lines.move_to(point(px(x0), px(y0)));
                    lines.line_to(point(px(x1), px(y1)));
                }
            }
            if let Ok(p) = lines.build() {
                window.paint_path(p, color);
            }
        },
    )
    .w(px(10.0))
    .h(px(10.0))
    .rounded(px(2.0))
    .overflow_hidden()
}

/// Proportional 200px 6-clock stacked bar with amber diagonal `Hatch` overlay for
/// `waited_ms` (matching `HistoryView.swift` bar & `Hatch`).
fn render_clock_bar(step: &Step, max_ms: f64, palette: &Palette) -> impl IntoElement {
    let values = [
        step.see.unwrap_or(0.0),
        step.send.unwrap_or(0.0),
        step.think.unwrap_or(0.0),
        step.act.unwrap_or(0.0),
        step.app.unwrap_or(0.0),
        step.check.unwrap_or(0.0),
    ];
    let waited = step.waited_ms.unwrap_or(0.0).max(0.0);
    let colors = palette.clock_colors();
    let track = palette.surface_sunken;
    let hatch_col = palette.hold;
    let denom = max_ms.max(1.0);

    canvas(
        move |_b, _w, _cx| (),
        move |bounds, _, window, _cx| {
            let ox = f32::from(bounds.origin.x);
            let oy = f32::from(bounds.origin.y);
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);

            // Track background
            let mut bg = PathBuilder::fill();
            bg.add_polygon(
                &[
                    point(px(ox), px(oy)),
                    point(px(ox + w), px(oy)),
                    point(px(ox + w), px(oy + h)),
                    point(px(ox), px(oy + h)),
                ],
                true,
            );
            if let Ok(p) = bg.build() {
                window.paint_path(p, track);
            }

            let mut cursor_x = ox;
            for (idx, (&val, &col)) in values.iter().zip(colors.iter()).enumerate() {
                if val <= 0.0 {
                    continue;
                }
                let seg_w = ((val / denom) as f32 * w).max(1.5).min(ox + w - cursor_x);
                if seg_w <= 0.0 {
                    continue;
                }

                // For the Act segment (idx == 3), split user wait time with amber diagonal hatch
                if idx == 3 && waited > 0.0 {
                    let wait_ms = waited.min(val);
                    let wait_w = ((wait_ms / val) as f32 * seg_w).min(seg_w);
                    let active_w = (seg_w - wait_w).max(0.0);

                    if active_w > 0.2 {
                        let mut p = PathBuilder::fill();
                        p.add_polygon(
                            &[
                                point(px(cursor_x), px(oy)),
                                point(px(cursor_x + active_w), px(oy)),
                                point(px(cursor_x + active_w), px(oy + h)),
                                point(px(cursor_x), px(oy + h)),
                            ],
                            true,
                        );
                        if let Ok(built) = p.build() {
                            window.paint_path(built, col);
                        }
                    }

                    // Hatched user-wait slice
                    let hx = cursor_x + active_w;
                    let mut hbg = PathBuilder::fill();
                    hbg.add_polygon(
                        &[
                            point(px(hx), px(oy)),
                            point(px(hx + wait_w), px(oy)),
                            point(px(hx + wait_w), px(oy + h)),
                            point(px(hx), px(oy + h)),
                        ],
                        true,
                    );
                    if let Ok(built) = hbg.build() {
                        window.paint_path(built, hatch_col.opacity(0.24));
                    }

                    let mut stripes =
                        PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
                            line_width: 1.3,
                            line_cap: LineCap::Butt,
                            ..Default::default()
                        }));
                    let mut x = hx - h;
                    while x < hx + wait_w + h {
                        let x0 = x.clamp(hx, hx + wait_w);
                        let y0 = oy + h - (x0 - x);
                        let x1 = (x + h).clamp(hx, hx + wait_w);
                        let y1 = oy + h - (x1 - x);
                        if y0 >= oy - 0.5 && y1 <= oy + h + 0.5 && (x1 - x0).abs() > 0.2 {
                            stripes.move_to(point(px(x0), px(y0.clamp(oy, oy + h))));
                            stripes.line_to(point(px(x1), px(y1.clamp(oy, oy + h))));
                        }
                        x += 5.0;
                    }
                    if let Ok(built) = stripes.build() {
                        window.paint_path(built, hatch_col);
                    }
                } else {
                    let mut seg = PathBuilder::fill();
                    seg.add_polygon(
                        &[
                            point(px(cursor_x), px(oy)),
                            point(px(cursor_x + seg_w), px(oy)),
                            point(px(cursor_x + seg_w), px(oy + h)),
                            point(px(cursor_x), px(oy + h)),
                        ],
                        true,
                    );
                    if let Ok(built) = seg.build() {
                        window.paint_path(built, col);
                    }
                }
                cursor_x += seg_w;
            }
        },
    )
    .w(px(190.0))
    .h(px(8.0))
    .rounded(px(4.0))
    .overflow_hidden()
    .flex_shrink_0()
}
