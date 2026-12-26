#![allow(dead_code)]
//! Freefall Linux Native Client in GPUI 0.3.0 — 1:1 visual, behavioral, and
//! usability parity with the macOS Freefall app (`app/Sources/FreefallApp/*`
//! and `app/Sources/FreefallClient/*`), preserving unique Linux real-time
//! staggered draw-on animations.
//!
//! Architecture:
//! - Transparent full-screen `Layer::Overlay` window: live vector drawings
//!   (with staggered draw-on + glowing tip), GuideInk, flight trail, click
//!   ripples, floating Drop, SpeechBubble, and ConfirmPill / LabelPill centered
//!   directly beneath the Drop. Zero invented top toolbar!
//! - Native Linux `StatusNotifierItem` tray icon (`ksni`) + Unix socket
//!   (`~/.freefall/gpui-ui.sock`) for single-instance & compositor shortcuts.
//! - Exact macOS floating windows:
//!   - Popover Command Box (`360px` wide)
//!   - Settings (`700×520`, 7 panes)
//!   - History (`780×520`, 6-clock bars + amber wait hatch)
//!   - Onboarding (`720×700`, 5-page gated flow with sky art & Practice stage)
//!   - Disclosure (`480×250`, standalone consent modal)

mod brain;
mod companion;
mod components;
mod core_app;
mod flight;
mod history;
mod icons;
mod input_linux;
mod onboarding;
mod overlay;
mod pill;
mod popover;
mod settings;
mod state;
mod theme;
mod tray;

use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, App, AppContext, Application, Bounds, Context, Entity, FocusHandle,
    Focusable, InteractiveElement, IntoElement, KeyDownEvent, LineCap, LineJoin, ParentElement,
    PathBuilder, PathStyle, Render, StatefulInteractiveElement, StrokeOptions, Styled, Window,
    WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowKind, WindowOptions,
    canvas, div,
    layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions},
    point, px, size,
};

use crate::companion::{
    render_bubble, render_drop, render_guide_ink, render_label_pill,
};
use crate::core_app::{AppCore, ManagedWindowKind, WindowCommand};
use crate::history::HistoryWindow;
use crate::onboarding::{DisclosureWindow, OnboardingWindow};
use crate::overlay::{apply_scaled_draw_line, interactive_card_rects, render_overlay};
use crate::pill::render_confirm_pill;
use crate::popover::PopoverWindow;
use crate::settings::{SettingsPane, SettingsWindow};
use crate::state::{AppState, OnboardingStep};
use crate::theme::{AppearancePreference, BuddyState, buddy};
use crate::tray::try_signal_existing;

const DOUBLE_ESC_WINDOW: Duration = Duration::from_millis(450);

#[derive(Clone, Debug, Default)]
struct LaunchArgs {
    shot: Option<String>,
    shot_theme: Option<AppearancePreference>,
    shot_pane: Option<SettingsPane>,
    shot_step: Option<OnboardingStep>,
    initial_action: Option<String>,
}

fn parse_args() -> LaunchArgs {
    let mut out = LaunchArgs::default();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--shot" => {
                if let Some(v) = args.get(i + 1) {
                    out.shot = Some(v.to_ascii_lowercase());
                    i += 1;
                }
            }
            "--theme" => {
                if let Some(v) = args.get(i + 1) {
                    out.shot_theme = match v.to_ascii_lowercase().as_str() {
                        "light" => Some(AppearancePreference::Light),
                        "dark" => Some(AppearancePreference::Dark),
                        _ => Some(AppearancePreference::System),
                    };
                    i += 1;
                }
            }
            "--pane" => {
                if let Some(v) = args.get(i + 1) {
                    out.shot_pane = match v.to_ascii_lowercase().as_str() {
                        "general" => Some(SettingsPane::General),
                        "voice" => Some(SettingsPane::Voice),
                        "models" => Some(SettingsPane::Models),
                        "safety" => Some(SettingsPane::Safety),
                        "shortcuts" => Some(SettingsPane::Shortcuts),
                        "privacy" => Some(SettingsPane::Privacy),
                        "about" => Some(SettingsPane::About),
                        _ => None,
                    };
                    i += 1;
                }
            }
            "--step" => {
                if let Some(v) = args.get(i + 1) {
                    out.shot_step = OnboardingStep::from_key(&v.to_ascii_lowercase());
                    i += 1;
                }
            }
            "--toggle" => out.initial_action = Some("toggle".into()),
            "--popover" => out.initial_action = Some("open".into()),
            "--talk" => out.initial_action = Some("talk".into()),
            "--settings" => out.initial_action = Some("settings".into()),
            "--history" => out.initial_action = Some("history".into()),
            "--onboarding" => out.initial_action = Some("onboarding".into()),
            "--disclosure" => out.initial_action = Some("disclosure".into()),
            "--stop" => out.initial_action = Some("stop".into()),
            "--quit" => out.initial_action = Some("quit".into()),
            _ => {}
        }
        i += 1;
    }
    out
}

/// Full-screen transparent overlay view (`Layer::Overlay`) hosting live drawings,
/// floating Drop, SpeechBubble, and ConfirmPill / LabelPill — plus the window
/// manager pump for Popover, Settings, History, Onboarding, and Disclosure.
struct OverlayWindow {
    core: Entity<AppCore>,
    focus_handle: FocusHandle,
    last_esc: Option<Instant>,
    last_input_rects: Vec<(i32, i32, i32, i32)>,
    shot_pane: Option<SettingsPane>,
    shot_step: Option<OnboardingStep>,
}

impl OverlayWindow {
    fn new(
        core: Entity<AppCore>,
        shot_pane: Option<SettingsPane>,
        shot_step: Option<OnboardingStep>,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        cx.observe(&core, |this, core, cx| {
            this.drain_window_commands(&core, cx);
            cx.notify();
        })
        .detach();
        Self {
            core,
            focus_handle,
            last_esc: None,
            last_input_rects: Vec::new(),
            shot_pane,
            shot_step,
        }
    }

    fn drain_window_commands(&mut self, core: &Entity<AppCore>, cx: &mut Context<Self>) {
        let cmds = core.update(cx, |c, _cx| std::mem::take(&mut c.pending_window_cmds));
        if cmds.is_empty() {
            return;
        }
        for cmd in cmds {
            match cmd {
                WindowCommand::TogglePopover => {
                    let existing = core.read(cx).window_handles.get(&ManagedWindowKind::Popover).copied();
                    if let Some(handle) = existing {
                        close_managed_window(core, ManagedWindowKind::Popover, handle, cx);
                    } else {
                        open_managed_window(
                            core,
                            ManagedWindowKind::Popover,
                            self.shot_pane,
                            self.shot_step,
                            cx,
                        );
                    }
                }
                WindowCommand::Open(kind) => {
                    open_managed_window(core, kind, self.shot_pane, self.shot_step, cx);
                }
                WindowCommand::Close(kind) => {
                    let existing = core.read(cx).window_handles.get(&kind).copied();
                    if let Some(handle) = existing {
                        close_managed_window(core, kind, handle, cx);
                    }
                }
                WindowCommand::RerunOnboarding => {
                    core.update(cx, |c, _cx| {
                        c.state.settings.onboarded = false;
                        c.state.settings.onboarding_resume_step = Some("agent".to_string());
                        c.state.save_settings();
                    });
                    if let Some(h) = core
                        .read(cx)
                        .window_handles
                        .get(&ManagedWindowKind::Settings)
                        .copied()
                    {
                        close_managed_window(core, ManagedWindowKind::Settings, h, cx);
                    }
                    open_managed_window(
                        core,
                        ManagedWindowKind::Onboarding,
                        None,
                        Some(OnboardingStep::Agent),
                        cx,
                    );
                }
                WindowCommand::Quit => {
                    core.update(cx, |c, _cx| c.disconnect());
                    cx.quit();
                }
            }
        }
    }

    fn handle_key_down(
        &mut self,
        ev: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ev.keystroke.key == "escape" {
            let now = Instant::now();
            let double = self
                .last_esc
                .is_some_and(|prev| now.duration_since(prev) <= DOUBLE_ESC_WINDOW);
            self.last_esc = Some(now);
            if double {
                self.core.update(cx, |c, cx| c.stop_all(cx));
            } else {
                // Single Esc cancels pending confirm pill or clears drawings
                let had_confirm = self.core.read(cx).buddy.confirm.is_some();
                if had_confirm {
                    self.core.update(cx, |c, cx| c.answer_confirm(false, cx));
                } else {
                    self.core.update(cx, |c, cx| c.clear_drawings_by_user(cx));
                }
            }
        }
    }
}

impl Focusable for OverlayWindow {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for OverlayWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vp_sz = window.viewport_size();
        let vp = (
            f32::from(vp_sz.width).max(320.0),
            f32::from(vp_sz.height).max(240.0),
        );

        let core_ref = self.core.read(cx);
        let palette = core_ref.palette(window);
        let now = core_ref.elapsed_secs;
        let drawings = core_ref.rendered_drawings();
        let copied_answers = core_ref.copied_answers.clone();

        let buddy_visible = core_ref.buddy.visible;
        let buddy_state = core_ref.buddy.state;
        let buddy_label = core_ref.buddy.label_text.clone();
        let buddy_tip = core_ref.buddy.tip;
        let buddy_center = core_ref.buddy.body_center();
        let buddy_breath = core_ref.buddy.breath;
        let buddy_tilt = core_ref.buddy.tilt;
        let buddy_scale = core_ref.buddy.scale;
        let buddy_shake = core_ref.buddy.shake;
        let buddy_mic = core_ref.buddy.mic_level;
        let buddy_time = core_ref.buddy.time;
        let burst_age = core_ref.buddy.burst_start.map(|s| buddy_time - s);
        let flight_trail = core_ref
            .buddy
            .flight
            .as_ref()
            .map(|f| f.trail())
            .unwrap_or_default();
        let click_ripples = core_ref.buddy.click_ripples.clone();
        let bubble = core_ref.buddy.bubble.clone();
        let confirm = core_ref.buddy.confirm.clone();
        let guide_ink = core_ref.buddy.ink.clone();

        // Keep viewport size synced inside AppCore
        if (core_ref.viewport_size.0 - vp.0).abs() > 1.0
            || (core_ref.viewport_size.1 - vp.1).abs() > 1.0
        {
            let core_vp = self.core.clone();
            cx.defer(move |cx| {
                core_vp.update(cx, |c, _cx| {
                    c.viewport_size = vp;
                });
            });
        }

        // Compute dynamic Wayland input region so everything except active controls is 100% click-through!
        let mut rects = interactive_card_rects(&drawings, vp);

        let drop_x = buddy_tip.0 + buddy_shake;
        let drop_y = buddy_tip.1;
        let cx_pos = buddy_center.0 + buddy_shake;
        let cy_pos = buddy_center.1;

        if buddy_visible {
            // Clickable 36×36 hitbox around Drop to toggle Popover conveniently
            rects.push((
                (drop_x - 4.0).max(0.0) as i32,
                (drop_y - 4.0).max(0.0) as i32,
                36,
                36,
            ));
        }

        let pill_top = if cy_pos + buddy::PILL_GAP + 46.0 > vp.1 {
            (cy_pos - buddy::PILL_GAP - 42.0).max(8.0)
        } else {
            (cy_pos + buddy::PILL_GAP + 4.0).clamp(8.0, (vp.1 - 46.0).max(8.0))
        };

        if let Some(c) = &confirm {
            let pw = c.estimated_width();
            let px_left = (cx_pos - pw * 0.5).clamp(8.0, (vp.0 - pw - 8.0).max(8.0));
            // Generous Wayland input hitbox so `Cancel` and `Now` buttons are always 100% clickable
            rects.push((
                (px_left - 8.0).max(0.0) as i32,
                (pill_top - 4.0).max(0.0) as i32,
                (pw.ceil() as i32) + 48,
                48,
            ));
        } else if buddy_visible && !buddy_label.is_empty() && buddy_state != BuddyState::Idle {
            let est_w = (buddy_label.chars().count() as f32 * 7.2 + 54.0).clamp(90.0, 280.0);
            let px_left = (cx_pos - est_w * 0.5).clamp(8.0, (vp.0 - est_w - 8.0).max(8.0));
            rects.push((px_left as i32, pill_top as i32, est_w.ceil() as i32, 32));
        }

        if rects != self.last_input_rects {
            let bounds_list: Vec<Bounds<gpui::Pixels>> = rects
                .iter()
                .map(|&(x, y, w, h)| {
                    Bounds::new(point(px(x as f32), px(y as f32)), size(px(w as f32), px(h as f32)))
                })
                .collect();
            window.set_input_region(Some(&bounds_list));
            self.last_input_rects = rects;
        }

        // Layer 1: GuideInk + Overlay Drawings (preserving unique Linux draw-on animations!)
        let c_dismiss = self.core.clone();
        let c_copied = self.core.clone();
        let drawings_layer = render_overlay(
            &drawings,
            now,
            vp,
            &copied_answers,
            &palette,
            move |uid, _w, cx| {
                c_dismiss.update(cx, |c, cx| c.dismiss_drawing(uid, cx));
            },
            move |uid, _w, cx| {
                c_copied.update(cx, |c, cx| {
                    c.copied_answers.insert(uid);
                    cx.notify();
                });
            },
        );

        // Layer 2: Flight Trail Dots + Click Ripples canvas
        let canopy_col = palette.canopy;
        let trail_and_ripples = canvas(
            move |_b, _w, _cx| (),
            move |bounds, _, window, _cx| {
                let ox = f32::from(bounds.origin.x);
                let oy = f32::from(bounds.origin.y);

                for dot in &flight_trail {
                    let r = dot.size * 0.5;
                    let pts: Vec<_> = (0..=12)
                        .map(|i| {
                            let a = (i as f32 / 12.0) * std::f32::consts::TAU;
                            point(px(ox + dot.x + r * a.cos()), px(oy + dot.y + r * a.sin()))
                        })
                        .collect();
                    let mut fill = PathBuilder::fill();
                    fill.add_polygon(&pts, true);
                    if let Ok(p) = fill.build() {
                        window.paint_path(p, canopy_col.opacity(dot.alpha));
                    }
                }

                for &(rx, ry, age) in &click_ripples {
                    let t = (age / 0.60).clamp(0.0, 1.0);
                    let eased = 1.0 - (1.0 - t).powi(3);
                    let r = 6.0 + 26.0 * eased;
                    let alpha = (1.0 - t) * 0.70;
                    let pts: Vec<_> = (0..=28)
                        .map(|i| {
                            let a = (i as f32 / 28.0) * std::f32::consts::TAU;
                            point(px(ox + rx + r * a.cos()), px(oy + ry + r * a.sin()))
                        })
                        .collect();
                    let mut ring = PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
                        line_width: 2.0 * (1.0 - t * 0.4),
                        line_cap: LineCap::Round,
                        line_join: LineJoin::Round,
                        ..Default::default()
                    }));
                    ring.add_polygon(&pts, true);
                    if let Ok(p) = ring.build() {
                        window.paint_path(p, canopy_col.opacity(alpha));
                    }
                }
            },
        )
        .absolute()
        .inset_0()
        .size_full();

        let mut root = div()
            .id("freefall-overlay-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .relative()
            .w_full()
            .h_full()
            .bg(gpui::transparent_black())
            .child(render_guide_ink(&guide_ink))
            .child(drawings_layer)
            .child(trail_and_ripples);

        // Layer 3: Floating Companion Drop + SpeechBubble + ConfirmPill / LabelPill
        if buddy_visible {
            let drop_size = buddy::SIZE * buddy_scale;
            let pad = 28.0_f32;
            let c_toggle = self.core.clone();

            root = root.child(
                div()
                    .id("floating-drop-hitbox")
                    .absolute()
                    .left(px(drop_x - pad))
                    .top(px(drop_y - pad))
                    .cursor_pointer()
                    .on_click(move |_ev, _w, cx| {
                        c_toggle.update(cx, |c, cx| {
                            c.queue_window_cmd(WindowCommand::TogglePopover, cx);
                        });
                    })
                    .child(render_drop(
                        buddy_state,
                        &palette,
                        drop_size,
                        buddy_breath,
                        buddy_tilt,
                        buddy_mic,
                        buddy_time,
                        burst_age,
                    )),
            );

            // SpeechBubble beside Drop (flips automatically when near right edge of screen,
            // and rises cleanly above ConfirmPill / LabelPill so it never overlaps them)
            if let Some(bub) = &bubble {
                let tail_on_left = cx_pos + 280.0 < vp.0;
                let bub_left = if tail_on_left {
                    (cx_pos + 24.0).clamp(8.0, (vp.0 - 256.0).max(8.0))
                } else {
                    (cx_pos - 268.0).max(8.0)
                };
                let est_lines = ((bub.text.chars().count() as f32 / 26.0).ceil()).clamp(1.0, 4.0);
                let est_h = 18.0 + est_lines * 19.0;
                let has_pill_below =
                    confirm.is_some() || (!buddy_label.is_empty() && buddy_state != BuddyState::Idle);
                let raw_top = if has_pill_below {
                    (cy_pos - 18.0).min(pill_top - est_h - 10.0)
                } else {
                    cy_pos - 22.0
                };
                let bub_top = raw_top.clamp(8.0, (vp.1 - est_h - 8.0).max(8.0));
                root = root.child(
                    div()
                        .absolute()
                        .left(px(bub_left))
                        .top(px(bub_top))
                        .child(render_bubble(bub, buddy_time, tail_on_left, &palette)),
                );
            }
        }

        // ConfirmPill replaces LabelPill centered directly below the Drop (`Overlay.swift`)
        if let Some(c) = &confirm {
            let pw = c.estimated_width();
            let px_left = (cx_pos - pw * 0.5).clamp(8.0, (vp.0 - pw - 8.0).max(8.0));
            let c_hover = self.core.clone();
            let c_cancel = self.core.clone();
            let c_now = self.core.clone();

            root = root.child(
                div()
                    .absolute()
                    .left(px(px_left))
                    .top(px(pill_top))
                    .child(render_confirm_pill(
                        c,
                        &palette,
                        move |hovered, _w, cx| {
                            c_hover.update(cx, |core, cx| {
                                if let Some(conf) = core.buddy.confirm.as_mut() {
                                    conf.hovered = hovered;
                                    cx.notify();
                                }
                            });
                        },
                        move |_w, cx| {
                            c_cancel.update(cx, |core, cx| core.answer_confirm(false, cx));
                        },
                        move |_w, cx| {
                            c_now.update(cx, |core, cx| core.answer_confirm(true, cx));
                        },
                    )),
            );
        } else if buddy_visible && !buddy_label.is_empty() && buddy_state != BuddyState::Idle {
            let est_w = (buddy_label.chars().count() as f32 * 7.2 + 54.0).clamp(90.0, 280.0);
            let px_left = (cx_pos - est_w * 0.5).clamp(8.0, (vp.0 - est_w - 8.0).max(8.0));
            let c_stop = self.core.clone();

            root = root.child(
                div()
                    .absolute()
                    .left(px(px_left))
                    .top(px(pill_top))
                    .child(render_label_pill(
                        buddy_state,
                        &buddy_label,
                        buddy_time,
                        &palette,
                        move |_w, cx| {
                            c_stop.update(cx, |core, cx| core.stop_all(cx));
                        },
                    )),
            );
        }

        root
    }
}

// =============================================================================
// Managed Floating Window Opener (LayerShell + Normal fallback)
// =============================================================================

fn close_managed_window(
    core: &Entity<AppCore>,
    kind: ManagedWindowKind,
    handle: AnyWindowHandle,
    cx: &mut Context<OverlayWindow>,
) {
    core.update(cx, |c, _cx| {
        c.window_handles.remove(&kind);
    });
    let _ = handle.update(cx, |_view, window, _cx| {
        window.remove_window();
    });
}

fn open_managed_window(
    core: &Entity<AppCore>,
    kind: ManagedWindowKind,
    shot_pane: Option<SettingsPane>,
    shot_step: Option<OnboardingStep>,
    cx: &mut Context<OverlayWindow>,
) {
    // If already open and alive, just focus/activate it.
    if let Some(existing) = core.read(cx).window_handles.get(&kind).copied() {
        let alive = existing
            .update(cx, |_view, window, _cx| {
                window.activate_window();
            })
            .is_ok();
        if alive {
            return;
        }
        core.update(cx, |c, _cx| {
            c.window_handles.remove(&kind);
        });
    }

    let (w, h, anchor, margin, namespace) = match kind {
        ManagedWindowKind::Popover => (
            384.0_f32,
            692.0_f32,
            Anchor::TOP | Anchor::RIGHT,
            (px(8.0), px(12.0), px(0.0), px(0.0)),
            "freefall-popover",
        ),
        ManagedWindowKind::Settings => (
            724.0,
            544.0,
            Anchor::empty(),
            (px(0.0), px(0.0), px(0.0), px(0.0)),
            "freefall-settings",
        ),
        ManagedWindowKind::History => (
            804.0,
            544.0,
            Anchor::empty(),
            (px(0.0), px(0.0), px(0.0), px(0.0)),
            "freefall-history",
        ),
        ManagedWindowKind::Onboarding => (
            744.0,
            724.0,
            Anchor::empty(),
            (px(0.0), px(0.0), px(0.0), px(0.0)),
            "freefall-onboarding",
        ),
        ManagedWindowKind::Disclosure => (
            504.0,
            310.0,
            Anchor::empty(),
            (px(0.0), px(0.0), px(0.0), px(0.0)),
            "freefall-disclosure",
        ),
    };

    let make_opts = move |use_layer_shell: bool| WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(0.0), px(0.0)),
            size(px(w), px(h)),
        ))),
        window_background: WindowBackgroundAppearance::Transparent,
        window_decorations: Some(WindowDecorations::Client),
        is_resizable: false,
        focus: true,
        show: true,
        kind: if use_layer_shell {
            WindowKind::LayerShell(LayerShellOptions {
                namespace: namespace.to_string(),
                layer: Layer::Top,
                anchor,
                exclusive_zone: None,
                exclusive_edge: None,
                margin: Some(margin),
                keyboard_interactivity: KeyboardInteractivity::OnDemand,
            })
        } else {
            WindowKind::Normal
        },
        ..Default::default()
    };

    let core_spawn = core.clone();
    cx.spawn(async move |_this, cx| {
        let mut opened: Result<AnyWindowHandle, String> = Err("unattempted".into());
        for use_layer_shell in [true, false] {
            let opts = make_opts(use_layer_shell);
            let core_c = core_spawn.clone();
            let res: Result<AnyWindowHandle, String> = match kind {
                ManagedWindowKind::Popover => cx
                    .open_window(opts, move |window, cx| {
                        let view = cx.new(|cx| PopoverWindow::new(core_c.clone(), cx));
                        let fh = view.read(cx).focus_handle(cx);
                        window.focus(&fh, cx);
                        view
                    })
                    .await
                    .map(Into::into)
                    .map_err(|e| format!("{e:#}")),
                ManagedWindowKind::Settings => cx
                    .open_window(opts, move |window, cx| {
                        let view = cx.new(|cx| {
                            let w = SettingsWindow::new(core_c.clone(), cx);
                            if let Some(p) = shot_pane {
                                w.with_pane(p)
                            } else {
                                w
                            }
                        });
                        let fh = view.read(cx).focus_handle(cx);
                        window.focus(&fh, cx);
                        view
                    })
                    .await
                    .map(Into::into)
                    .map_err(|e| format!("{e:#}")),
                ManagedWindowKind::History => cx
                    .open_window(opts, move |window, cx| {
                        let view = cx.new(|cx| HistoryWindow::new(core_c.clone(), cx));
                        let fh = view.read(cx).focus_handle(cx);
                        window.focus(&fh, cx);
                        view
                    })
                    .await
                    .map(Into::into)
                    .map_err(|e| format!("{e:#}")),
                ManagedWindowKind::Onboarding => cx
                    .open_window(opts, move |window, cx| {
                        let view =
                            cx.new(|cx| OnboardingWindow::new(core_c.clone(), shot_step, cx));
                        let fh = view.read(cx).focus_handle(cx);
                        window.focus(&fh, cx);
                        view
                    })
                    .await
                    .map(Into::into)
                    .map_err(|e| format!("{e:#}")),
                ManagedWindowKind::Disclosure => cx
                    .open_window(opts, move |window, cx| {
                        let view = cx.new(|cx| DisclosureWindow::new(core_c.clone(), cx));
                        let fh = view.read(cx).focus_handle(cx);
                        window.focus(&fh, cx);
                        view
                    })
                    .await
                    .map(Into::into)
                    .map_err(|e| format!("{e:#}")),
            };
            if res.is_ok() {
                opened = res;
                break;
            }
            opened = res;
        }
        if let Ok(handle) = opened {
            let _ = core_spawn.update(cx, |c, _cx| {
                c.window_handles.insert(kind, handle);
            });
        }
    })
    .detach();
}

// =============================================================================
// Entry Point
// =============================================================================

fn main() {
    let args = parse_args();

    // Forward CLI control flags to an already-running Freefall instance if present
    if args.shot.is_none()
        && let Some(cmd) = &args.initial_action
        && try_signal_existing(cmd)
    {
        return;
    }

    let is_shot = args.shot.is_some();

    Application::with_platform(gpui_platform::current_platform(false)).run(move |cx: &mut App| {
        let mut state = if is_shot {
            AppState::sample_for_shot()
        } else {
            AppState::load()
        };
        if let Some(theme_override) = args.shot_theme {
            state.settings.appearance = theme_override;
        }

        let core = cx.new(|cx| AppCore::new(state, is_shot, cx));

        // Configure shot-mode showcase scenarios for visual verification against macOS screenshots
        if let Some(shot_kind) = &args.shot {
            core.update(cx, |c, cx| match shot_kind.as_str() {
                "popover" => {
                    c.buddy.visible = false;
                    c.queue_window_cmd(WindowCommand::Open(ManagedWindowKind::Popover), cx);
                }
                "settings" => {
                    c.buddy.visible = false;
                    c.queue_window_cmd(WindowCommand::Open(ManagedWindowKind::Settings), cx);
                }
                "history" => {
                    c.buddy.visible = false;
                    c.queue_window_cmd(WindowCommand::Open(ManagedWindowKind::History), cx);
                }
                "onboarding" => {
                    c.buddy.visible = false;
                    c.queue_window_cmd(WindowCommand::Open(ManagedWindowKind::Onboarding), cx);
                }
                "disclosure" => {
                    c.buddy.visible = false;
                    c.queue_window_cmd(WindowCommand::Open(ManagedWindowKind::Disclosure), cx);
                }
                "confirm" => {
                    c.buddy.visible = true;
                    c.buddy.tip = (940.0, 480.0);
                    c.buddy.say("Ready to send the quarterly update to the team.");
                    if let Some(b) = c.buddy.bubble.as_mut() {
                        b.elapsed_secs = 1.0;
                    }
                    c.buddy
                        .request_confirm("shot-1".into(), "Press Search".into(), 3.0);
                    if let Some(conf) = c.buddy.confirm.as_mut() {
                        conf.hovered = true;
                        conf.remaining_secs = 2.4;
                    }
                }
                "draw" => {
                    c.buddy.visible = true;
                    c.buddy.tip = (720.0, 520.0);
                    c.buddy.set_state(BuddyState::Working, Some("Guiding".into()));
                    c.buddy.say("Follow steps 1 and 2 to complete the search.");
                    if let Some(b) = c.buddy.bubble.as_mut() {
                        b.elapsed_secs = 1.0;
                    }
                    let now = 0.0;
                    for line in [
                        r#"box 560 190 290 100 "Search field" @b1 color=#FF6233 keep"#,
                        r#"step 1 540 240 "Type query" @s1 color=#FF6233 keep"#,
                        r#"arrow 705 300 985 245 "Then click here" @a1 color=#5E9BFF keep"#,
                        r#"circle 1030 245 36 "Search" @c1 color=#1FA971 keep"#,
                        r#"card 640 370 "Tip: Press Enter or click Search to filter results." @n1 color=#F2A600 keep"#,
                        "answer 1260 220 \"## Search Guide\\n- Enter **Jev** in the field\\n1. Click the highlighted **Search** button\\n2. Review matching contacts\\n---\\nPress Esc anytime to clear.\" @ans1 color=#FF6233 keep",
                    ] {
                        let _ = apply_scaled_draw_line(&mut c.draw_board, line, now, 1.0, 1.0);
                    }
                    c.elapsed_secs = 2.0; // Animations finished cleanly for crisp screenshot
                }
                "states" => {
                    c.buddy.visible = true;
                    c.buddy.tip = (920.0, 440.0);
                    c.buddy.set_state(BuddyState::Listening, Some("Listening".into()));
                    c.buddy.raw_mic_level = 0.65;
                    c.buddy.mic_level = 0.65;
                    c.buddy.transcript("Search the directory for Jev");
                }
                _ => {
                    c.queue_window_cmd(WindowCommand::Open(ManagedWindowKind::Popover), cx);
                }
            });
        } else {
            // Normal production launch
            core.update(cx, |c, cx| {
                c.refresh_tray();
                match args.initial_action.as_deref() {
                    Some("settings") => {
                        c.queue_window_cmd(WindowCommand::Open(ManagedWindowKind::Settings), cx);
                    }
                    Some("history") => {
                        c.queue_window_cmd(WindowCommand::Open(ManagedWindowKind::History), cx);
                    }
                    Some("onboarding") => {
                        c.queue_window_cmd(WindowCommand::Open(ManagedWindowKind::Onboarding), cx);
                    }
                    Some("disclosure") => {
                        c.queue_window_cmd(WindowCommand::Open(ManagedWindowKind::Disclosure), cx);
                    }
                    _ => {
                        if !c.state.settings.onboarded {
                            c.queue_window_cmd(
                                WindowCommand::Open(ManagedWindowKind::Onboarding),
                                cx,
                            );
                        } else {
                            c.queue_window_cmd(
                                WindowCommand::Open(ManagedWindowKind::Popover),
                                cx,
                            );
                            if c.state.disclosure_accepted() {
                                c.connect(cx);
                            }
                        }
                    }
                }
            });
        }

        // Open the transparent full-screen Overlay window
        let overlay_bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(0.0), px(0.0)));
        let overlay_opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(overlay_bounds)),
            titlebar: None,
            window_background: WindowBackgroundAppearance::Transparent,
            window_decorations: Some(WindowDecorations::Client),
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            focus: false,
            show: true,
            app_id: Some("ai.freefall.gpui-overlay".to_string()),
            kind: WindowKind::LayerShell(LayerShellOptions {
                namespace: "freefall-overlay".to_string(),
                layer: Layer::Overlay,
                anchor: Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
                exclusive_zone: Some(px(-1.0)),
                exclusive_edge: None,
                margin: Some((px(0.0), px(0.0), px(0.0), px(0.0))),
                keyboard_interactivity: KeyboardInteractivity::None,
            }),
            ..Default::default()
        };

        let core_overlay = core.clone();
        let shot_pane = args.shot_pane;
        let shot_step = args.shot_step;
        let task = cx.open_window(overlay_opts, move |window, cx| {
            window.set_input_region(Some(&[]));
            let view =
                cx.new(|cx| OverlayWindow::new(core_overlay.clone(), shot_pane, shot_step, cx));
            // Drain initial window commands immediately on first frame
            let v_clone = view.clone();
            cx.defer(move |cx| {
                v_clone.update(cx, |this, cx| {
                    let c = this.core.clone();
                    this.drain_window_commands(&c, cx);
                });
            });
            view
        });
        cx.spawn(async move |_cx| {
            if let Err(err) = task.await {
                eprintln!("freefall overlay open_window error: {err:#}");
            }
        })
        .detach();
    });
}
