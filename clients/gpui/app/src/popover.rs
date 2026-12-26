//! Exact 360px macOS Popover / Command Box ported 1:1 from
//! `app/Sources/FreefallApp/PopoverView.swift` and verified against
//! `assets/freefall-app-popover-dark.png` and `assets/freefall-app-popover-light.png`.
//!
//! No full-width top toolbar — this is the genuine macOS Freefall command box!

use gpui::{
    App, Context, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::components::{
    format_ago, format_duration, format_elapsed, render_canopy_switch, render_drop_mark,
    render_keycap, render_link_button, render_mode_segments, render_primary_button,
    render_secondary_button, render_section_header, render_step_glyph,
};
use crate::core_app::{AppCore, ManagedWindowKind, WindowCommand};
use crate::icons::{IconKind, icon};
use crate::state::{ConnectionStatus, StepStatus, now_epoch_secs, provider_by_name};
use crate::theme::{BuddyState, InputMode, radius, typography, window_shadows};

pub struct PopoverWindow {
    core: Entity<AppCore>,
    focus_handle: FocusHandle,
    cursor_pos: usize,
}

impl PopoverWindow {
    pub fn new(core: Entity<AppCore>, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        let draft_len = core.read(cx).state.draft.chars().count();
        cx.observe(&core, |_this, _core, cx| cx.notify()).detach();
        Self {
            core,
            focus_handle,
            cursor_pos: draft_len,
        }
    }

    fn handle_key_down(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ev.keystroke.modifiers.control {
            match ev.keystroke.key.as_str() {
                "v" | "V" => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        let cleaned: String = text
                            .chars()
                            .map(|c| if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c })
                            .filter(|c| !c.is_control())
                            .collect();
                        if !cleaned.is_empty() {
                            self.core.update(cx, |c, cx| {
                                insert_str_at_char(&mut c.state.draft, &mut self.cursor_pos, &cleaned);
                                cx.notify();
                            });
                        }
                    }
                    return;
                }
                "u" | "U" | "backspace" => {
                    self.core.update(cx, |c, cx| {
                        c.state.draft.clear();
                        self.cursor_pos = 0;
                        cx.notify();
                    });
                    return;
                }
                "space" => {
                    self.core.update(cx, |c, cx| c.toggle_listening(cx));
                    return;
                }
                _ => {}
            }
        }

        match ev.keystroke.key.as_str() {
            "escape" => {
                // Close popover cleanly on Esc (returning focus to previous app)
                self.core.update(cx, |c, cx| {
                    c.queue_window_cmd(WindowCommand::Close(ManagedWindowKind::Popover), cx);
                });
                window.remove_window();
            }
            "enter" => {
                let text = self.core.read(cx).state.draft.clone();
                if !text.trim().is_empty() {
                    let close_for_drive =
                        self.core.read(cx).state.effective_mode() == InputMode::Drive;
                    self.cursor_pos = 0;
                    self.core.update(cx, |c, cx| {
                        if close_for_drive {
                            c.window_handles.remove(&ManagedWindowKind::Popover);
                        }
                        c.ask(text, false, cx);
                    });
                    if close_for_drive {
                        window.remove_window();
                    }
                }
            }
            "backspace" => {
                self.core.update(cx, |c, cx| {
                    delete_char_before(&mut c.state.draft, &mut self.cursor_pos);
                    cx.notify();
                });
            }
            "delete" => {
                self.core.update(cx, |c, cx| {
                    delete_char_at(&mut c.state.draft, self.cursor_pos);
                    cx.notify();
                });
            }
            "left" => {
                if self.cursor_pos > 0 {
                    self.cursor_pos -= 1;
                    cx.notify();
                }
            }
            "right" => {
                let len = self.core.read(cx).state.draft.chars().count();
                if self.cursor_pos < len {
                    self.cursor_pos += 1;
                    cx.notify();
                }
            }
            "home" => {
                self.cursor_pos = 0;
                cx.notify();
            }
            "end" => {
                self.cursor_pos = self.core.read(cx).state.draft.chars().count();
                cx.notify();
            }
            "space" => {
                self.core.update(cx, |c, cx| {
                    insert_str_at_char(&mut c.state.draft, &mut self.cursor_pos, " ");
                    cx.notify();
                });
            }
            _ => {
                if !ev.keystroke.modifiers.control && !ev.keystroke.modifiers.alt {
                    if let Some(ch) = ev.keystroke.key_char.as_deref() {
                        if !ch.is_empty() && ch.chars().all(|c| !c.is_control()) {
                            self.core.update(cx, |c, cx| {
                                insert_str_at_char(&mut c.state.draft, &mut self.cursor_pos, ch);
                                cx.notify();
                            });
                        }
                    } else if ev.keystroke.key.chars().count() == 1 {
                        let k = ev.keystroke.key.clone();
                        self.core.update(cx, |c, cx| {
                            insert_str_at_char(&mut c.state.draft, &mut self.cursor_pos, &k);
                            cx.notify();
                        });
                    }
                }
            }
        }
    }
}

impl Focusable for PopoverWindow {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for PopoverWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.core.read(cx).palette(window);
        let core_ref = self.core.read(cx);
        let state = &core_ref.state;
        let time_secs = core_ref.elapsed_secs as f32;
        let now_epoch = now_epoch_secs();

        let (status_word, status_color) = match &state.status {
            ConnectionStatus::Off => ("Not connected", palette.ink3),
            ConnectionStatus::Connecting => ("Connecting", palette.hold),
            ConnectionStatus::Unreachable(_) => ("Not reachable", palette.cutaway),
            ConnectionStatus::Connected => {
                let s = state.display_label();
                if s == BuddyState::Idle {
                    ("Ready", palette.landed)
                } else {
                    (s.word(), palette.state_dot(s))
                }
            }
        };

        let is_focused = self.focus_handle.is_focused(window);
        let caret_visible = is_focused && ((time_secs * 2.0) as u64 % 2 == 0);
        let draft = state.draft.clone();
        let draft_len = draft.chars().count();
        if self.cursor_pos > draft_len {
            self.cursor_pos = draft_len;
        }

        // Cloned handles for click callbacks
        let c_settings_gear = self.core.clone();
        let c_mic = self.core.clone();
        let c_retry = self.core.clone();
        let c_offer = self.core.clone();
        let c_offer_other = self.core.clone();
        let c_live = self.core.clone();
        let c_mode = self.core.clone();
        let c_stop = self.core.clone();
        let c_ans_dismiss = self.core.clone();
        let c_ans_copy = self.core.clone();
        let c_ans_insert = self.core.clone();
        let c_ans_report = self.core.clone();
        let c_see_all = self.core.clone();
        let c_hist_footer = self.core.clone();
        let c_sett_footer = self.core.clone();
        let c_quit = self.core.clone();
        let focus_ask = self.focus_handle.clone();

        // 1. Header (`px 14, pt 12, pb 10`)
        let header = div()
            .w_full()
            .px(px(14.0))
            .pt(px(12.0))
            .pb(px(10.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(render_drop_mark(16.0, &palette))
                    .child(
                        div()
                            .text_size(px(typography::HEADLINE))
                            .font_weight(FontWeight::BOLD)
                            .text_color(palette.ink)
                            .child("Freefall"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(5.0))
                            .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(status_color))
                            .child(
                                div()
                                    .text_size(px(typography::CAPTION))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette.ink2)
                                    .child(status_word),
                            ),
                    )
                    .child(
                        div()
                            .id("popover-settings-gear")
                            .cursor_pointer()
                            .w(px(24.0))
                            .h(px(24.0))
                            .rounded(px(6.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_click(move |_ev, _w, cx| {
                                c_settings_gear.update(cx, |c, cx| {
                                    c.queue_window_cmd(
                                        WindowCommand::Open(ManagedWindowKind::Settings),
                                        cx,
                                    );
                                });
                            })
                            .child(icon(IconKind::Gear, 14.0, palette.ink2)),
                    ),
            );

        // 2. Ask Field (`h 40`, `pl 6 pr 8`, `rounded 8`, `surface_sunken`)
        let listening = state.listening;
        let mic_btn = div()
            .id("popover-mic-btn")
            .cursor_pointer()
            .w(px(28.0))
            .h(px(28.0))
            .rounded_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(if listening {
                palette.canopy
            } else {
                gpui::transparent_black()
            })
            .border_1()
            .border_color(if listening {
                gpui::transparent_black()
            } else {
                palette.canopy
            })
            .on_click(move |_ev, _w, cx| {
                c_mic.update(cx, |c, cx| c.toggle_listening(cx));
            })
            .child(icon(
                IconKind::Mic,
                13.0,
                if listening {
                    gpui::white()
                } else {
                    palette.canopy
                },
            ));

        let display_draft = if draft.is_empty() {
            format!(
                "{}Ask Freefall to do something",
                if caret_visible { "|" } else { "" }
            )
        } else {
            let (before, after) = split_at_char(&draft, self.cursor_pos);
            if caret_visible {
                format!("{before}|{after}")
            } else {
                draft.clone()
            }
        };

        let ask_field = div()
            .id("popover-ask-field")
            .cursor_text()
            .mx(px(14.0))
            .h(px(40.0))
            .pl(px(6.0))
            .pr(px(8.0))
            .rounded(px(radius::FIELD))
            .bg(palette.surface_sunken)
            .border_1()
            .border_color(if is_focused {
                palette.canopy.opacity(0.60)
            } else {
                palette.hairline
            })
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .on_click(move |_ev, window, cx| {
                window.focus(&focus_ask, cx);
            })
            .child(mic_btn)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(typography::BODY))
                    .text_color(if draft.is_empty() {
                        palette.ink3
                    } else {
                        palette.ink
                    })
                    .child(display_draft),
            )
            .child(render_keycap(
                &state.settings.talk_shortcut,
                listening,
                &palette,
            ));

        // 3. Talk hint (`px 14 pt 6`)
        let talk_hint = div()
            .w_full()
            .px(px(14.0))
            .pt(px(6.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(4.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(5.0))
                    .child(
                        div()
                            .text_size(px(typography::CAPTION))
                            .text_color(palette.ink2)
                            .child("Hold"),
                    )
                    .child(render_keycap(
                        &state.settings.talk_shortcut,
                        false,
                        &palette,
                    ))
                    .child(
                        div()
                            .text_size(px(typography::CAPTION))
                            .text_color(palette.ink2)
                            .child("to talk"),
                    ),
            )
            .child(
                div()
                    .text_size(px(typography::CAPTION))
                    .text_color(palette.ink3)
                    .child("Instant: “scroll down”"),
            );

        // 4. Live Toggle + ModeSegments + Mode note (`px 14 pt 10 pb 12`)
        let live_on = state.live;
        let live_sub = if live_on {
            state
                .live_detail
                .clone()
                .unwrap_or_else(|| "Listening and watching".to_string())
        } else {
            "Talk while it watches and acts".to_string()
        };

        let live_row = div()
            .w_full()
            .pb(px(3.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .w(px(6.0))
                            .h(px(6.0))
                            .rounded_full()
                            .bg(if live_on { palette.canopy } else { palette.ink3 }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .child(
                                div()
                                    .text_size(px(typography::LABEL))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.ink)
                                    .child("Live"),
                            )
                            .child(
                                div()
                                    .text_size(px(typography::CAPTION))
                                    .text_color(palette.ink2)
                                    .child(live_sub),
                            ),
                    ),
            )
            .child(render_canopy_switch(
                "popover-live-switch",
                live_on,
                false,
                &palette,
                move |_w, cx| {
                    c_live.update(cx, |c, cx| c.set_live(!live_on, cx));
                },
            ));

        let mode_note = if provider_by_name(&state.settings.provider).scripted()
            && state.settings.mode != InputMode::Guide
        {
            "The Demo model always runs as a dry run (or Guide): it plans and clicks nothing."
        } else {
            state.settings.mode.note()
        };

        let mode_section = div()
            .w_full()
            .px(px(14.0))
            .pt(px(10.0))
            .pb(px(12.0))
            .flex()
            .flex_col()
            .gap(px(7.0))
            .child(live_row)
            .child(render_mode_segments(
                "popover-mode",
                state.settings.mode,
                state.settings.drive_consent,
                &palette,
                move |m, _w, cx| {
                    c_mode.update(cx, |c, cx| c.set_mode(m, cx));
                },
            ))
            .child(
                div()
                    .text_size(px(typography::CALLOUT))
                    .text_color(palette.ink2)
                    .child(mode_note),
            );

        // 5. Scrollable Activity Section (Confirm + Answer + Now + Recent)
        let mut activity = div()
            .id("popover-activity-scroll")
            .w_full()
            .max_h(px(470.0))
            .overflow_y_scroll()
            .flex()
            .flex_col();

        // 5.0 Active Confirmation Card (mirrors floating ConfirmPill so confirmation is always
        // actionable even if the user is looking inside the Popover)
        if let Some(conf) = &core_ref.buddy.confirm {
            let secs = conf.remaining_secs.ceil().max(0.0) as u32;
            let c_conf_cancel = self.core.clone();
            let c_conf_now = self.core.clone();
            let c_conf_hover = self.core.clone();
            activity = activity
                .child(div().w_full().h(px(1.0)).bg(palette.hairline))
                .child(
                    div().p(px(14.0)).child(
                        div()
                            .id("popover-confirm-card")
                            .on_hover(move |hovered, _w, cx| {
                                c_conf_hover.update(cx, |c, cx| {
                                    if let Some(cf) = c.buddy.confirm.as_mut() {
                                        cf.hovered = *hovered;
                                        cx.notify();
                                    }
                                });
                            })
                            .w_full()
                            .p(px(10.0))
                            .rounded(px(radius::CARD))
                            .bg(palette.surface_sunken)
                            .border_1()
                            .border_color(palette.hold.opacity(0.45))
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_size(px(typography::CAPTION))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(palette.hold)
                                            .child("Waiting for confirmation"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(typography::MONO))
                                            .text_color(palette.hold)
                                            .child(format!("in {secs} s")),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .text_size(px(typography::BODY))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.ink)
                                    .child(conf.summary.clone()),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(render_secondary_button(
                                        "popover-confirm-cancel",
                                        "Cancel",
                                        true,
                                        &palette,
                                        move |_w, cx| {
                                            c_conf_cancel.update(cx, |c, cx| {
                                                c.answer_confirm(false, cx);
                                            });
                                        },
                                    ))
                                    .child(render_primary_button(
                                        "popover-confirm-now",
                                        "Now",
                                        conf.shown_secs >= crate::pill::APPROVE_SETTLE_SECS,
                                        &palette,
                                        move |_w, cx| {
                                            c_conf_now.update(cx, |c, cx| {
                                                c.answer_confirm(true, cx);
                                            });
                                        },
                                    )),
                            ),
                    ),
                );
        }

        // 5a. Answer / What happened card
        if let Some(ans) = &state.answer {
            let is_problem = state.answer_is_problem;
            let header_title = if is_problem { "What happened" } else { "Answer" };
            let dismiss_btn = render_link_button(
                "popover-answer-dismiss",
                "Dismiss",
                palette.ink2,
                move |_w, cx| {
                    c_ans_dismiss.update(cx, |c, cx| {
                        c.state.answer = None;
                        c.state.answer_note = None;
                        cx.notify();
                    });
                },
            )
            .into_any_element();

            let mut btn_row = div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(render_secondary_button(
                    "popover-answer-copy",
                    "Copy",
                    true,
                    &palette,
                    move |_w, cx| {
                        c_ans_copy.update(cx, |c, cx| c.copy_answer(cx));
                    },
                ));

            if !is_problem {
                btn_row = btn_row.child(render_secondary_button(
                    "popover-answer-insert",
                    "Insert",
                    true,
                    &palette,
                    move |_w, cx| {
                        c_ans_insert.update(cx, |c, cx| c.insert_answer(cx));
                    },
                ));
            } else {
                btn_row = btn_row.child(render_secondary_button(
                    "popover-answer-report",
                    "Copy a report",
                    true,
                    &palette,
                    move |_w, cx| {
                        c_ans_report.update(cx, |c, cx| c.copy_report(cx));
                    },
                ));
            }

            if let Some(note) = &state.answer_note {
                btn_row = btn_row.child(
                    div()
                        .ml_auto()
                        .text_size(px(typography::CAPTION))
                        .text_color(palette.ink2)
                        .child(note.clone()),
                );
            }

            activity = activity
                .child(div().w_full().h(px(1.0)).bg(palette.hairline))
                .child(
                    div().p(px(14.0)).child(
                        div()
                            .w_full()
                            .p(px(10.0))
                            .rounded(px(radius::CARD))
                            .bg(palette.surface_sunken)
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(render_section_header(
                                header_title,
                                Some(dismiss_btn),
                                &palette,
                            ))
                            .child(
                                div()
                                    .w_full()
                                    .text_size(px(typography::BODY))
                                    .text_color(palette.ink)
                                    .line_height(px(18.0))
                                    .child(ans.clone()),
                            )
                            .child(btn_row),
                    ),
                );
        }

        // 5b. Now active task card (matches `freefall-app-popover-dark.png` & `light.png`)
        if let Some(task) = state.current_task() {
            let mut steps_col = div().relative().w_full().flex().flex_col();
            if task.steps.len() > 1 {
                steps_col = steps_col.child(
                    div()
                        .absolute()
                        .left(px(7.5))
                        .top(px(8.0))
                        .bottom(px(8.0))
                        .w(px(1.0))
                        .bg(palette.hairline_strong),
                );
            }
            for step in &task.steps {
                let is_emphasis = matches!(step.status, StepStatus::Active | StepStatus::Waiting);
                let text_col = if step.status == StepStatus::Todo {
                    palette.ink3
                } else {
                    palette.ink
                };
                let right_meta = if step.status == StepStatus::Waiting {
                    let secs = core_ref
                        .buddy
                        .confirm
                        .as_ref()
                        .map(|c| c.remaining_secs.ceil().max(0.0) as u32)
                        .unwrap_or(state.settings.countdown);
                    Some((format!("in {secs} s"), palette.hold))
                } else if step.total_ms() > 0.0 {
                    Some((format!("{:.1} s", step.total_ms() / 1000.0), palette.ink3))
                } else {
                    None
                };

                let mut row = div()
                    .w_full()
                    .h(px(24.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(render_step_glyph(step.status, time_secs, &palette))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .truncate()
                            .text_size(px(typography::BODY))
                            .font_weight(if is_emphasis {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(text_col)
                            .child(step.text.clone()),
                    );
                if let Some((txt, col)) = right_meta {
                    row = row.child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(typography::MONO))
                            .text_color(col)
                            .child(txt),
                    );
                }
                steps_col = steps_col.child(row);
            }

            let now_card = div()
                .w_full()
                .p(px(14.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(render_section_header("Now", None, &palette))
                .child(
                    div()
                        .w_full()
                        .p(px(10.0))
                        .rounded(px(radius::CARD))
                        .bg(palette.surface_sunken)
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .w_full()
                                .pb(px(8.0))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(typography::HEADLINE))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(palette.ink)
                                        .child(task.title.clone()),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(px(typography::MONO))
                                        .text_color(palette.ink2)
                                        .child(format_elapsed(task.duration(now_epoch))),
                                )
                                .child(
                                    div()
                                        .id("popover-stop-btn")
                                        .cursor_pointer()
                                        .h(px(22.0))
                                        .px(px(7.0))
                                        .rounded_full()
                                        .bg(palette.surface)
                                        .border_1()
                                        .border_color(palette.hairline_strong)
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(4.0))
                                        .on_click(move |_ev, _w, cx| {
                                            c_stop.update(cx, |c, cx| c.stop_all(cx));
                                        })
                                        .child(
                                            div()
                                                .w(px(7.0))
                                                .h(px(7.0))
                                                .rounded(px(1.5))
                                                .bg(palette.cutaway),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(typography::LABEL))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.ink)
                                                .child("Stop"),
                                        ),
                                ),
                        )
                        .child(steps_col),
                );

            activity = activity
                .child(div().w_full().h(px(1.0)).bg(palette.hairline))
                .child(now_card);
        }

        // 5c. Recent tasks section
        let recent_list = state.recent_tasks();
        let see_all = render_link_button("popover-see-all", "See all", palette.ink2, move |_w, cx| {
            c_see_all.update(cx, |c, cx| {
                c.queue_window_cmd(WindowCommand::Open(ManagedWindowKind::History), cx);
            });
        })
        .into_any_element();

        let mut recent_col = div()
            .w_full()
            .p(px(14.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(render_section_header("Recent", Some(see_all), &palette));

        if recent_list.is_empty() {
            recent_col = recent_col.child(
                div()
                    .h(px(26.0))
                    .flex()
                    .items_center()
                    .text_size(px(typography::CALLOUT))
                    .text_color(palette.ink2)
                    .child("Nothing yet. Ask for something above."),
            );
        } else {
            for t in recent_list {
                recent_col = recent_col.child(
                    div()
                        .w_full()
                        .h(px(26.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(render_step_glyph(
                            if t.landed() {
                                StepStatus::Done
                            } else {
                                StepStatus::Failed
                            },
                            time_secs,
                            &palette,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .truncate()
                                .text_size(px(typography::BODY))
                                .text_color(palette.ink)
                                .child(t.title.clone()),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(typography::MONO))
                                .text_color(palette.ink3)
                                .child(format_duration(t.duration(now_epoch))),
                        )
                        .child(
                            div()
                                .w(px(34.0))
                                .flex_shrink_0()
                                .flex()
                                .justify_end()
                                .text_size(px(typography::CAPTION))
                                .text_color(palette.ink3)
                                .child(format_ago(t.started, now_epoch)),
                        ),
                );
            }
        }

        activity = activity
            .child(div().w_full().h(px(1.0)).bg(palette.hairline))
            .child(recent_col);

        // 6. Footer (`px 14 py 9`)
        let footer = div()
            .w_full()
            .px(px(14.0))
            .py(px(9.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(14.0))
                    .child(render_link_button(
                        "popover-footer-history",
                        "History",
                        palette.ink2,
                        move |_w, cx| {
                            c_hist_footer.update(cx, |c, cx| {
                                c.queue_window_cmd(
                                    WindowCommand::Open(ManagedWindowKind::History),
                                    cx,
                                );
                            });
                        },
                    ))
                    .child(render_link_button(
                        "popover-footer-settings",
                        "Settings",
                        palette.ink2,
                        move |_w, cx| {
                            c_sett_footer.update(cx, |c, cx| {
                                c.queue_window_cmd(
                                    WindowCommand::Open(ManagedWindowKind::Settings),
                                    cx,
                                );
                            });
                        },
                    )),
            )
            .child(render_link_button(
                "popover-footer-quit",
                "Quit",
                palette.ink2,
                move |_w, cx| {
                    c_quit.update(cx, |c, cx| {
                        c.queue_window_cmd(WindowCommand::Quit, cx);
                    });
                },
            ));

        // Assemble Popover card (exact 360px wide)
        let mut card = div()
            .w(px(360.0))
            .rounded(px(radius::POPOVER))
            .bg(palette.surface)
            .border_1()
            .border_color(palette.hairline)
            .shadow(window_shadows())
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(header);

        // Optional Brain problem notice
        if let Some(note) = &state.brain_note
            && state.status != ConnectionStatus::Connected
        {
            let failed = matches!(state.status, ConnectionStatus::Unreachable(_));
            let mut row = div()
                .w_full()
                .px(px(14.0))
                .pb(px(10.0))
                .flex()
                .flex_row()
                .items_start()
                .gap(px(8.0))
                .child(if failed {
                    icon(IconKind::Warning, 13.0, palette.cutaway).into_any_element()
                } else {
                    div()
                        .mt(px(4.0))
                        .w(px(6.0))
                        .h(px(6.0))
                        .rounded_full()
                        .bg(palette.hold)
                        .into_any_element()
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(typography::CALLOUT))
                        .text_color(palette.ink2)
                        .child(note.clone()),
                );
            if failed {
                row = row.child(render_link_button(
                    "popover-brain-retry",
                    "Retry",
                    palette.canopy,
                    move |_w, cx| {
                        c_retry.update(cx, |c, cx| c.connect(cx));
                    },
                ));
            }
            card = card.child(row);
        }

        // Optional Sending status indicator (when connected)
        if state.status == ConnectionStatus::Connected {
            card = card.child(
                div()
                    .w_full()
                    .px(px(14.0))
                    .pb(px(10.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(palette.canopy))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(typography::CALLOUT))
                            .text_color(palette.ink2)
                            .child(state.sending_text()),
                    ),
            );
        }

        // Optional Model offer card (Demo / missing key)
        if let Some(offer) = state.model_offer() {
            let has_prov = offer.provider.is_some();
            let mut btn_row = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(render_primary_button(
                    "popover-offer-accept",
                    offer.title.clone(),
                    true,
                    &palette,
                    move |_w, cx| {
                        c_offer.update(cx, |c, cx| {
                            if !c.accept_model_offer(cx) {
                                c.queue_window_cmd(
                                    WindowCommand::Open(ManagedWindowKind::Settings),
                                    cx,
                                );
                            }
                        });
                    },
                ));
            if has_prov {
                btn_row = btn_row.child(render_link_button(
                    "popover-offer-other",
                    "Other models",
                    palette.ink2,
                    move |_w, cx| {
                        c_offer_other.update(cx, |c, cx| {
                            c.queue_window_cmd(
                                WindowCommand::Open(ManagedWindowKind::Settings),
                                cx,
                            );
                        });
                    },
                ));
            }
            card = card.child(
                div().px(px(14.0)).pb(px(10.0)).child(
                    div()
                        .w_full()
                        .p(px(10.0))
                        .rounded(px(radius::CARD))
                        .bg(palette.surface_sunken)
                        .border_1()
                        .border_color(palette.hold.opacity(0.6))
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_start()
                                .gap(px(8.0))
                                .child(icon(IconKind::Warning, 13.0, palette.hold))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(typography::CALLOUT))
                                        .text_color(palette.ink)
                                        .child(offer.note),
                                ),
                        )
                        .child(btn_row),
                ),
            );
        }

        card = card
            .child(ask_field)
            .child(talk_hint)
            .child(mode_section)
            .child(activity)
            .child(div().w_full().h(px(1.0)).bg(palette.hairline))
            .child(footer);

        // Transparent outer frame with margin for crisp window shadows
        div()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .size_full()
            .p(px(8.0))
            .bg(gpui::transparent_black())
            .flex()
            .flex_col()
            .items_end()
            .child(card)
    }
}

fn char_to_byte_idx(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(s.len())
}

fn split_at_char(s: &str, char_idx: usize) -> (&str, &str) {
    let b = char_to_byte_idx(s, char_idx);
    (&s[..b], &s[b..])
}

pub fn insert_str_at_char(s: &mut String, cursor: &mut usize, ins: &str) {
    let b = char_to_byte_idx(s, *cursor);
    s.insert_str(b, ins);
    *cursor += ins.chars().count();
}

pub fn delete_char_before(s: &mut String, cursor: &mut usize) {
    if *cursor == 0 {
        return;
    }
    let end = char_to_byte_idx(s, *cursor);
    let start = char_to_byte_idx(s, *cursor - 1);
    s.replace_range(start..end, "");
    *cursor -= 1;
}

pub fn delete_char_at(s: &mut String, cursor: usize) {
    let len = s.chars().count();
    if cursor >= len {
        return;
    }
    let start = char_to_byte_idx(s, cursor);
    let end = char_to_byte_idx(s, cursor + 1);
    s.replace_range(start..end, "");
}
