//! Freefall Companion (the Drop), `BuddyModel` state machine, `LabelPill`, and
//! `SpeechBubble` ported 1:1 from `BuddyViews.swift`, `BuddyModel.swift`, and
//! `Overlay.swift`:
//! - Drop 28×28 with tangent flight tilt (±40°), idle breathing (after 2s),
//!   listening concentric mic-reactive rings, thinking diagonal shimmer band,
//!   done green burst ring, error 3-cycle horizontal shake + 4s auto-reset.
//! - LabelPill centered below the Drop (26pt capsule, pulsing dot, thinking
//!   shimmer text, clickable 18×18 Stop button).
//! - SpeechBubble beside the Drop (flips left/right near screen edge, curved
//!   tail, Transcript ink2+caret vs Say ink+type-on 22ms/char capped 0.9s).
//! - Guide Ink shapes (circle, highlight, arrow, label, text, dashed rect).

use gpui::{
    Div, FontWeight, Hsla, InteractiveElement, IntoElement, LineCap, LineJoin, ParentElement,
    PathBuilder, PathStyle, Pixels, Point, StatefulInteractiveElement, StrokeOptions, Styled,
    canvas, div, point, px, rgb, rgba,
};

use crate::flight::Flight;
use crate::pill::{ConfirmOutcome, ConfirmPillState};
use crate::theme::{
    BuddyState, CursorSpeed, Palette, buddy, duration, floating_shadows, radius, typography,
};

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum BubbleStyle {
    Transcript,
    Say,
}

/// Speech bubble attached to the Companion (`BuddyModel.Bubble`).
#[derive(Clone, Debug)]
pub struct BubbleState {
    pub text: String,
    pub style: BubbleStyle,
    pub elapsed_secs: f32,
}

impl BubbleState {
    pub fn say(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            style: BubbleStyle::Say,
            elapsed_secs: 0.0,
        }
    }

    pub fn transcript(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            style: BubbleStyle::Transcript,
            elapsed_secs: 0.0,
        }
    }

    fn typed_duration(&self) -> f32 {
        let n = self.text.chars().count().max(1) as f32;
        (buddy::BUBBLE_REVEAL_PER_CHAR_SECS * n).min(buddy::BUBBLE_REVEAL_CAP_SECS)
    }

    fn fade_start(&self) -> f32 {
        let words = self.text.split_whitespace().count() as f32;
        self.typed_duration() + 3.0 + 0.04 * words
    }

    pub fn tick(&mut self, dt_secs: f32) -> bool {
        self.elapsed_secs += dt_secs.max(0.0);
        match self.style {
            BubbleStyle::Transcript => true,
            BubbleStyle::Say => self.elapsed_secs <= self.fade_start() + duration::SLOW_SECS,
        }
    }

    /// Characters visible at current time (type-on 22ms/char capped at 0.9s).
    pub fn visible_text(&self) -> String {
        if self.style == BubbleStyle::Transcript {
            return self.text.clone();
        }
        let total = self.text.chars().count();
        if total == 0 {
            return String::new();
        }
        let per = buddy::BUBBLE_REVEAL_PER_CHAR_SECS
            .min(buddy::BUBBLE_REVEAL_CAP_SECS / total as f32)
            .max(0.001);
        let count = ((self.elapsed_secs / per).floor().max(0.0) as usize).min(total);
        self.text.chars().take(count).collect()
    }

    pub fn opacity(&self) -> f32 {
        if self.style == BubbleStyle::Transcript {
            return 1.0;
        }
        let fade_in = (self.elapsed_secs / 0.15).clamp(0.0, 1.0);
        let fs = self.fade_start();
        let fade_out = if self.elapsed_secs < fs {
            1.0
        } else {
            (1.0 - (self.elapsed_secs - fs) / duration::SLOW_SECS).clamp(0.0, 1.0)
        };
        fade_in.min(fade_out)
    }
}

/// Guide ink primitive (`BuddyModel.Ink`).
#[derive(Clone, Debug)]
pub struct GuideInk {
    pub shape: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub end: Option<(f32, f32)>,
    pub text: Option<String>,
    pub color: Hsla,
    pub remaining: f32,
    pub fade: f32,
}

impl GuideInk {
    pub fn opacity(&self) -> f32 {
        if self.fade <= 0.0 {
            return if self.remaining > 0.0 { 1.0 } else { 0.0 };
        }
        (self.remaining / self.fade).clamp(0.0, 1.0)
    }
}

/// Full companion state matching `BuddyModel.swift`.
pub struct BuddyModel {
    pub state: BuddyState,
    pub label_text: String,
    pub visible: bool,
    pub follow_pointer: bool,
    pub tip: (f32, f32),
    pub velocity: (f32, f32),
    pub tilt: f32,
    pub scale: f32,
    pub breath: f32,
    pub shake: f32,
    pub time: f32,
    pub mic_level: f32,
    pub raw_mic_level: f32,
    pub flight: Option<Flight>,
    pub hold_until: Option<f32>,
    pub last_state_change: f32,
    pub error_start: Option<f32>,
    pub state_reset_at: Option<f32>,
    pub burst_start: Option<f32>,
    pub click_ripples: Vec<(f32, f32, f32)>,
    pub bubble: Option<BubbleState>,
    pub confirm: Option<ConfirmPillState>,
    pub ink: Vec<GuideInk>,
}

impl BuddyModel {
    pub fn new(initial_tip: (f32, f32)) -> Self {
        Self {
            state: BuddyState::Idle,
            label_text: String::new(),
            visible: true,
            follow_pointer: true,
            tip: initial_tip,
            velocity: (0.0, 0.0),
            tilt: 0.0,
            scale: 1.0,
            breath: 0.0,
            shake: 0.0,
            time: 0.0,
            mic_level: 0.0,
            raw_mic_level: 0.0,
            flight: None,
            hold_until: None,
            last_state_change: 0.0,
            error_start: None,
            state_reset_at: None,
            burst_start: None,
            click_ripples: Vec::new(),
            bubble: None,
            confirm: None,
            ink: Vec::new(),
        }
    }

    pub fn set_state(&mut self, state: BuddyState, text: Option<String>) {
        let changed = state != self.state;
        self.state = state;
        self.label_text = text.unwrap_or_else(|| state.word().to_string());
        if changed {
            self.last_state_change = self.time;
        }
        self.error_start = (state == BuddyState::Error).then_some(self.time);
        if state == BuddyState::Done {
            self.burst_start = Some(self.time);
        }
        self.state_reset_at = matches!(state, BuddyState::Error | BuddyState::Done)
            .then_some(self.time + 4.0);
    }

    pub fn show_error(&mut self, msg: &str) {
        let short = fit_pill_notice(msg, 40);
        self.set_state(BuddyState::Error, Some(short));
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.bubble = Some(BubbleState::say(text));
    }

    pub fn transcript(&mut self, text: impl Into<String>) {
        self.bubble = Some(BubbleState::transcript(text));
    }

    pub fn fly_to(
        &mut self,
        target: (f32, f32),
        speed: CursorSpeed,
        ripple: bool,
        hold_secs: Option<f32>,
    ) {
        let f = Flight::plan(self.tip, target, speed, ripple);
        self.hold_until = hold_secs.map(|h| self.time + h + f.duration);
        self.flight = Some(f);
    }

    pub fn request_confirm(&mut self, id: String, summary: String, countdown: f32) {
        self.confirm = Some(ConfirmPillState::new(id, summary, countdown));
        self.set_state(BuddyState::Waiting, Some("Waiting for you".to_string()));
    }

    pub fn clear_ink(&mut self) {
        self.ink.clear();
        self.hold_until = None;
    }

    /// Returns `true` if any visual property changed and needs repainting,
    /// plus an optional `(confirm_id, approved)` if a confirmation timed out.
    pub fn advance(&mut self, dt: f32, pointer: Option<(f32, f32)>) -> (bool, Option<(String, bool)>) {
        self.time += dt;
        let mut dirty = false;
        let mut timed_out_confirm = None;

        // Smoothed mic level (40ms attack, 180ms release) matching BuddyModel.swift:334
        let tau = if self.raw_mic_level > self.mic_level {
            0.04
        } else {
            0.18
        };
        let lv = self.mic_level + (self.raw_mic_level - self.mic_level) * (1.0 - (-dt / tau).exp());
        if (lv - self.mic_level).abs() > 0.002 {
            self.mic_level = lv;
            dirty = true;
        }
        if self.state == BuddyState::Listening || self.state == BuddyState::Thinking {
            dirty = true;
        }

        // Flight progression
        if let Some(f) = self.flight.as_mut() {
            dirty = true;
            let done = f.tick(dt);
            let (pt, tilt, scale) = f.current_pose();
            self.tip = pt;
            self.tilt = tilt;
            self.scale = scale;
            if done {
                let end = f.end;
                let ripple = f.ripple_on_land;
                self.flight = None;
                self.tilt = 0.0;
                self.scale = 1.0;
                if ripple {
                    self.click_ripples.push((end.0, end.1, 0.0));
                }
            }
        } else if self.follow_pointer
            && !matches!(self.state, BuddyState::Working | BuddyState::Waiting)
            && self.hold_until.is_none_or(|h| self.time >= h)
            && let Some((px, py)) = pointer
        {
            // Critically-damped spring toward pointer + rest offset (BuddyModel.swift:361)
            let tx = px + buddy::REST_OFFSET_X;
            let ty = py + buddy::REST_OFFSET_Y;
            let dx = tx - self.tip.0;
            let dy = ty - self.tip.1;
            if dx * dx + dy * dy > 0.25 || self.velocity.0.abs() > 0.5 || self.velocity.1.abs() > 0.5 {
                let k = 120.0_f32;
                let damp = 2.0 * k.sqrt() * 0.72;
                let ax = k * dx - damp * self.velocity.0;
                let ay = k * dy - damp * self.velocity.1;
                self.velocity.0 += ax * dt;
                self.velocity.1 += ay * dt;
                self.tip.0 += self.velocity.0 * dt;
                self.tip.1 += self.velocity.1 * dt;
                dirty = true;
            }
        }

        // Idle breathing 2s after last state change (BuddyModel.swift:376)
        if self.flight.is_none() && self.time - self.last_state_change > 2.0 {
            let phase = (self.time - self.last_state_change - 2.0) / buddy::BREATH_PERIOD_SECS;
            let new_breath = (1.0 - (std::f32::consts::TAU * phase).cos()) * 0.5;
            if (new_breath - self.breath).abs() > 0.002 {
                self.breath = new_breath;
                if self.visible {
                    dirty = true;
                }
            }
        } else if self.breath != 0.0 {
            self.breath = 0.0;
            dirty = true;
        }

        // Error 3-cycle horizontal shake: 6pt over 0.4s (BuddyModel.swift:382)
        if let Some(es) = self.error_start {
            let elapsed = self.time - es;
            if elapsed < 0.4 {
                self.shake = 6.0
                    * ((elapsed / 0.4) * 3.0 * std::f32::consts::TAU).sin()
                    * (1.0 - elapsed / 0.4);
                dirty = true;
            } else if self.shake != 0.0 {
                self.shake = 0.0;
                dirty = true;
            }
        } else if self.shake != 0.0 {
            self.shake = 0.0;
            dirty = true;
        }

        // Auto-reset Error/Done to Idle after 4s
        if let Some(reset_t) = self.state_reset_at
            && self.time >= reset_t
        {
            self.state_reset_at = None;
            self.set_state(BuddyState::Idle, Some(String::new()));
            dirty = true;
        }

        // Done burst ring (0.7s)
        if let Some(bs) = self.burst_start {
            if self.time - bs < 0.7 {
                dirty = true;
            } else {
                self.burst_start = None;
                dirty = true;
            }
        }

        // Click ripples (0.6s)
        if !self.click_ripples.is_empty() {
            dirty = true;
            self.click_ripples.retain_mut(|(_, _, age)| {
                *age += dt;
                *age < 0.60
            });
        }

        // Speech bubble
        if let Some(b) = self.bubble.as_mut() {
            dirty = true;
            if !b.tick(dt) {
                self.bubble = None;
            }
        }

        // Confirm pill countdown (fail-closed)
        if let Some(c) = self.confirm.as_mut() {
            dirty = true;
            c.tick(dt);
            if c.outcome == ConfirmOutcome::TimedOut {
                let id = c.id.clone();
                self.confirm = None;
                self.set_state(BuddyState::Idle, Some(String::new()));
                timed_out_confirm = Some((id, false));
            }
        }

        // Guide ink fade-out
        if !self.ink.is_empty() {
            dirty = true;
            self.ink.retain_mut(|i| {
                i.remaining -= dt;
                i.remaining > 0.0
            });
        }

        if let Some(h) = self.hold_until
            && self.time >= h
        {
            self.hold_until = None;
            self.velocity = (0.0, 0.0);
        }

        (dirty, timed_out_confirm)
    }

    pub fn body_center(&self) -> (f32, f32) {
        (
            self.tip.0 + buddy::TIP_TO_CENTER_X,
            self.tip.1 + buddy::TIP_TO_CENTER_Y,
        )
    }
}

fn fit_pill_notice(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let mut out = String::new();
    for word in trimmed.split_whitespace() {
        let next_len = if out.is_empty() {
            word.chars().count()
        } else {
            out.chars().count() + 1 + word.chars().count()
        };
        if next_len > max_chars.saturating_sub(1) {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    if out.is_empty() {
        trimmed.chars().take(max_chars).collect()
    } else {
        out
    }
}

/// Render the 28×28 Drop companion glyph matching `DropShape` + `BuddyView` in `BuddyViews.swift`:
/// includes listening rings, done burst ring, thinking diagonal shimmer, flight tilt,
/// specular highlight, white 1.6pt border, and inner state glyph.
#[allow(clippy::too_many_arguments)]
pub fn render_drop(
    state: BuddyState,
    palette: &Palette,
    size_px: f32,
    breath: f32,
    tilt_deg: f32,
    mic_level: f32,
    time_secs: f32,
    burst_age: Option<f32>,
) -> impl IntoElement {
    let (glow, glow_w, _glow_y) = palette.state_glow(state);
    let [c_hi, c_mid, c_deep] = palette.state_gradient_colors(state);
    let canopy = palette.canopy;
    let sky = palette.sky;
    let landed = palette.landed;
    let stroke_white = rgba(0xFFFFFFF2);
    let highlight = rgba(0xFFFFFF59);
    let breath_scale = 1.0 + 0.035 * breath;
    let bob = -1.5 * breath;
    let tilt_rad = tilt_deg.to_radians();

    // Expand canvas box slightly to accommodate listening rings & burst ring around (16, 16)
    let pad = 28.0_f32;
    let total_size = size_px + pad * 2.0;

    let drop_canvas = canvas(
        move |_bounds, _window, _cx| (),
        move |bounds, _, window, _cx| {
            let base_k = size_px / buddy::SIZE;
            let k = base_k * breath_scale;
            let origin_x = f32::from(bounds.origin.x) + pad;
            let origin_y = f32::from(bounds.origin.y) + pad;
            let pivot_x = origin_x + 16.0 * base_k;
            let pivot_y = origin_y + 16.0 * base_k + bob;

            let cos_t = tilt_rad.cos();
            let sin_t = tilt_rad.sin();
            let pt = |x: f32, y: f32| -> Point<Pixels> {
                let lx = (x - 16.0) * k;
                let ly = (y - 16.0) * k;
                let rx = lx * cos_t - ly * sin_t;
                let ry = lx * sin_t + ly * cos_t;
                point(px(pivot_x + rx), px(pivot_y + ry))
            };

            let circle_at = |cx: f32, cy: f32, r: f32, segs: usize| -> Vec<Point<Pixels>> {
                (0..=segs)
                    .map(|i| {
                        let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
                        point(px(cx + r * a.cos()), px(cy + r * a.sin()))
                    })
                    .collect()
            };

            let round_stroke = |width: f32| {
                PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
                    line_width: width,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Default::default()
                }))
            };

            // 1. Listening voice-reactive concentric rings (`BuddyViews.swift:76-90`)
            if state == BuddyState::Listening {
                let lv = mic_level.clamp(0.0, 1.0);
                let r1 = 11.0 * base_k * (1.0 + lv * 0.9);
                let mut ring1 = round_stroke(1.6 * base_k);
                ring1.add_polygon(&circle_at(pivot_x, pivot_y, r1, 32), true);
                if let Ok(p) = ring1.build() {
                    window.paint_path(p, canopy.opacity(0.55));
                }

                let r2 = 11.0 * base_k * (1.3 + lv * 1.3);
                let mut ring2 = round_stroke(1.2 * base_k);
                ring2.add_polygon(&circle_at(pivot_x, pivot_y, r2, 32), true);
                if let Ok(p) = ring2.build() {
                    window.paint_path(p, canopy.opacity(0.22));
                }
            }

            // 2. Done burst ring (`BuddyViews.swift:91-97`)
            if let Some(b) = burst_age
                && (0.0..0.6).contains(&b)
            {
                let progress = b / 0.6;
                let r = 11.0 * base_k * (0.6 + 1.6 * progress);
                let mut ring = round_stroke(2.0 * base_k);
                ring.add_polygon(&circle_at(pivot_x, pivot_y, r, 32), true);
                if let Ok(p) = ring.build() {
                    window.paint_path(p, landed.opacity(0.5 * (1.0 - progress)));
                }
            }

            // Build DropShape outline points
            let mut pts = Vec::with_capacity(34);
            pts.push(pt(3.0, 3.0));
            let cx = 16.0_f32;
            let cy = 16.0_f32;
            let r = 9.0_f32;
            let a0 = (7.34_f32 - cy).atan2(18.43_f32 - cx);
            let mut a1 = (18.43_f32 - cy).atan2(7.34_f32 - cx);
            if a1 < a0 {
                a1 += std::f32::consts::TAU;
            }
            for i in 0..=28 {
                let a = a0 + (a1 - a0) * (i as f32 / 28.0);
                pts.push(pt(cx + r * a.cos(), cy + r * a.sin()));
            }

            // 3. Soft outer glow halo
            let mut outer_halo = round_stroke(glow_w * 1.15 * k);
            outer_halo.add_polygon(&pts, true);
            if let Ok(p) = outer_halo.build() {
                window.paint_path(p, glow.opacity(0.25));
            }
            let mut inner_glow = round_stroke(glow_w * 0.65 * k);
            inner_glow.add_polygon(&pts, true);
            if let Ok(p) = inner_glow.build() {
                window.paint_path(p, glow.opacity(0.50));
            }

            // 4. Filled Drop body + shaded gradient approximation
            let mut fill_builder = PathBuilder::fill();
            fill_builder.add_polygon(&pts, true);
            if let Ok(p) = fill_builder.build() {
                window.paint_path(p, c_mid);
            }

            let mut hi_builder = PathBuilder::fill();
            let hi_pts: Vec<_> = (0..=18)
                .map(|i| {
                    let a = (i as f32 / 18.0) * std::f32::consts::TAU;
                    let lx = 6.2 * a.cos();
                    let ly = 5.0 * a.sin();
                    let ang = -std::f32::consts::FRAC_PI_4;
                    pt(
                        13.2 + lx * ang.cos() - ly * ang.sin(),
                        13.0 + lx * ang.sin() + ly * ang.cos(),
                    )
                })
                .collect();
            hi_builder.add_polygon(&hi_pts, true);
            if let Ok(p) = hi_builder.build() {
                window.paint_path(p, c_hi.opacity(0.45));
            }

            let mut deep_builder = PathBuilder::fill();
            let deep_pts: Vec<_> = (0..=18)
                .map(|i| {
                    let a = (i as f32 / 18.0) * std::f32::consts::PI - 0.35;
                    pt(16.6 + 7.2 * a.cos(), 17.6 + 6.4 * a.sin())
                })
                .collect();
            deep_builder.add_polygon(&deep_pts, true);
            if let Ok(p) = deep_builder.build() {
                window.paint_path(p, c_deep.opacity(0.55));
            }

            // 5. Thinking shimmer band sweeping across every 1.1s (`BuddyViews.swift:127-139`)
            if state == BuddyState::Thinking {
                let phase = (time_secs % 1.1) / 1.1;
                let band_cx = 7.0 + 18.0 * phase;
                let band_cy = 7.0 + 18.0 * phase;
                let shimmer_alpha = ((std::f32::consts::PI * phase).sin()).clamp(0.0, 1.0);
                let mut sh_sky = PathBuilder::fill();
                let sh_pts: Vec<_> = (0..=16)
                    .map(|i| {
                        let a = (i as f32 / 16.0) * std::f32::consts::TAU;
                        let lx = 3.2 * a.cos();
                        let ly = 7.8 * a.sin();
                        let ang = 0.44_f32; // ~25 deg
                        pt(
                            (band_cx + lx * ang.cos() - ly * ang.sin()).clamp(6.0, 24.0),
                            (band_cy + lx * ang.sin() + ly * ang.cos()).clamp(6.0, 24.0),
                        )
                    })
                    .collect();
                sh_sky.add_polygon(&sh_pts, true);
                if let Ok(p) = sh_sky.build() {
                    window.paint_path(p, sky.opacity(0.45 * shimmer_alpha));
                }
                let mut sh_w = PathBuilder::fill();
                let shw_pts: Vec<_> = (0..=14)
                    .map(|i| {
                        let a = (i as f32 / 14.0) * std::f32::consts::TAU;
                        let lx = 1.8 * a.cos();
                        let ly = 6.2 * a.sin();
                        let ang = 0.44_f32;
                        pt(
                            (band_cx + lx * ang.cos() - ly * ang.sin()).clamp(7.0, 23.0),
                            (band_cy + lx * ang.sin() + ly * ang.cos()).clamp(7.0, 23.0),
                        )
                    })
                    .collect();
                sh_w.add_polygon(&shw_pts, true);
                if let Ok(p) = sh_w.build() {
                    window.paint_path(p, rgb(0xFFFFFF).opacity(0.65 * shimmer_alpha));
                }
            }

            // 6. Specular highlight ellipse 9x6 rotated -45° at (12.5, 12.5)
            let mut spec = PathBuilder::fill();
            let spec_pts: Vec<_> = (0..=16)
                .map(|i| {
                    let a = (i as f32 / 16.0) * std::f32::consts::TAU;
                    let lx = 4.5 * a.cos();
                    let ly = 3.0 * a.sin();
                    let ang = -std::f32::consts::FRAC_PI_4;
                    pt(
                        12.5 + lx * ang.cos() - ly * ang.sin(),
                        12.5 + lx * ang.sin() + ly * ang.cos(),
                    )
                })
                .collect();
            spec.add_polygon(&spec_pts, true);
            if let Ok(p) = spec.build() {
                window.paint_path(p, highlight);
            }

            // 7. Crisp white border 1.6pt
            let mut border = round_stroke(1.6 * k);
            border.add_polygon(&pts, true);
            if let Ok(p) = border.build() {
                window.paint_path(p, stroke_white);
            }

            // 8. Inner state glyph at (16, 16)
            match state {
                BuddyState::Paused | BuddyState::Waiting => {
                    for bar_x in [13.8_f32, 18.2_f32] {
                        let mut b = round_stroke(2.2 * k);
                        b.move_to(pt(bar_x, 13.0));
                        b.line_to(pt(bar_x, 19.0));
                        if let Ok(p) = b.build() {
                            window.paint_path(p, rgb(0xFFFFFF));
                        }
                    }
                }
                BuddyState::Done => {
                    let mut b = round_stroke(2.0 * k);
                    b.move_to(pt(12.4, 16.1));
                    b.line_to(pt(14.9, 18.7));
                    b.line_to(pt(19.6, 13.3));
                    if let Ok(p) = b.build() {
                        window.paint_path(p, rgb(0xFFFFFF));
                    }
                }
                BuddyState::Error => {
                    let mut stem = round_stroke(2.1 * k);
                    stem.move_to(pt(16.0, 12.2));
                    stem.line_to(pt(16.0, 16.2));
                    if let Ok(p) = stem.build() {
                        window.paint_path(p, rgb(0xFFFFFF));
                    }
                    let mut dot = PathBuilder::fill();
                    let dpts: Vec<_> = (0..=10)
                        .map(|i| {
                            let a = (i as f32 / 10.0) * std::f32::consts::TAU;
                            pt(16.0 + 1.2 * a.cos(), 19.2 + 1.2 * a.sin())
                        })
                        .collect();
                    dot.add_polygon(&dpts, true);
                    if let Ok(p) = dot.build() {
                        window.paint_path(p, rgb(0xFFFFFF));
                    }
                }
                _ => {}
            }
        },
    )
    .w(px(total_size))
    .h(px(total_size));

    div()
        .relative()
        .w(px(total_size))
        .h(px(total_size))
        .child(drop_canvas)
}

/// Floating LabelPill (`BuddyViews.swift:142-194`): height 26pt, capsule,
/// pl 10 / pr 4, 6×6 dot, label text (sky shimmer when Thinking), clickable 18×18 Stop button.
pub fn render_label_pill(
    state: BuddyState,
    text: &str,
    time_secs: f32,
    palette: &Palette,
    on_stop: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
) -> Div {
    let dot_opacity = if state == BuddyState::Listening {
        0.55 + 0.45 * (std::f32::consts::TAU * time_secs / 1.2).cos()
    } else {
        1.0
    };
    let dot_color = palette.state_dot(state).opacity(dot_opacity);

    // Subtle Thinking shimmer sweep across characters matching `BuddyViews.swift:181-189`
    let label_el: Div = if state == BuddyState::Thinking {
        let phase = (time_secs % 1.1) / 1.1;
        let chars: Vec<char> = text.chars().collect();
        let len = chars.len().max(1) as f32;
        let mut row = div().flex().flex_row().items_center();
        for (i, ch) in chars.into_iter().enumerate() {
            let pos = (i as f32 + 0.5) / len;
            let dist = (pos - phase).abs();
            let blend = (1.0 - dist / 0.25).clamp(0.0, 1.0);
            let col = if blend > 0.35 {
                palette.sky
            } else {
                palette.ink
            };
            row = row.child(
                div()
                    .text_size(px(typography::LABEL))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(col)
                    .child(ch.to_string()),
            );
        }
        row
    } else {
        div()
            .whitespace_nowrap()
            .text_size(px(typography::LABEL))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(palette.ink)
            .child(text.to_string())
    };

    div()
        .h(px(26.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(7.0))
        .pl(px(10.0))
        .pr(px(4.0))
        .rounded_full()
        .bg(palette.material_tint)
        .border_1()
        .border_color(palette.hairline)
        .shadow(floating_shadows(1.0))
        .child(
            div()
                .w(px(6.0))
                .h(px(6.0))
                .rounded_full()
                .flex_shrink_0()
                .bg(dot_color),
        )
        .child(label_el)
        .child(
            div()
                .id("label-pill-stop-btn")
                .cursor_pointer()
                .w(px(18.0))
                .h(px(18.0))
                .flex_shrink_0()
                .rounded_full()
                .bg(palette.ink.opacity(0.10))
                .flex()
                .items_center()
                .justify_center()
                .on_click(move |_ev, window, cx| on_stop(window, cx))
                .child(
                    div()
                        .w(px(7.0))
                        .h(px(7.0))
                        .rounded(px(1.5))
                        .bg(palette.ink),
                ),
        )
}

/// Companion SpeechBubble matching `SpeechBubble` + `BubbleShape` in `BuddyViews.swift:273-320`.
/// Supports both `tail_on_left: true` and `tail_on_left: false` (flips automatically near right edge).
pub fn render_bubble(
    bubble: &BubbleState,
    time_secs: f32,
    tail_on_left: bool,
    palette: &Palette,
) -> Div {
    let opacity = bubble.opacity();
    let visible = bubble.visible_text();
    let lift_y = -4.0 * (1.0 - opacity);
    let tail_fill = palette.material_tint.opacity(opacity);
    let tail_border = palette.hairline.opacity(opacity);
    let is_transcript = bubble.style == BubbleStyle::Transcript;
    let show_cursor = is_transcript && (time_secs % 1.0) < 0.5;

    let text_color = if is_transcript {
        palette.ink2.opacity(opacity)
    } else {
        palette.ink.opacity(opacity)
    };

    let mut content = div()
        .flex()
        .flex_row()
        .items_end()
        .flex_wrap()
        .child(
            div()
                .max_w(px(216.0))
                .text_size(px(typography::BUBBLE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(text_color)
                .line_height(px(19.0))
                .child(visible),
        );

    if show_cursor {
        content = content.child(
            div()
                .ml(px(2.0))
                .w(px(1.5))
                .h(px(15.0))
                .bg(palette.canopy.opacity(opacity)),
        );
    }

    let tail = canvas(
        move |_bounds, _window, _cx| (),
        move |bounds, _, window, _cx| {
            let x = f32::from(bounds.origin.x);
            let y = f32::from(bounds.origin.y);
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);

            let mut fill = PathBuilder::fill();
            let mut edge = PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
                line_width: 1.0,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            }));

            if tail_on_left {
                fill.move_to(point(px(x + w), px(y)));
                fill.curve_to(
                    point(px(x), px(y + h * 0.50)),
                    point(px(x + w * 0.35), px(y + h * 0.20)),
                );
                fill.curve_to(
                    point(px(x + w), px(y + h)),
                    point(px(x + w * 0.35), px(y + h * 0.80)),
                );
                fill.close();

                edge.move_to(point(px(x + w), px(y)));
                edge.curve_to(
                    point(px(x), px(y + h * 0.50)),
                    point(px(x + w * 0.35), px(y + h * 0.20)),
                );
                edge.curve_to(
                    point(px(x + w), px(y + h)),
                    point(px(x + w * 0.35), px(y + h * 0.80)),
                );
            } else {
                fill.move_to(point(px(x), px(y)));
                fill.curve_to(
                    point(px(x + w), px(y + h * 0.50)),
                    point(px(x + w * 0.65), px(y + h * 0.20)),
                );
                fill.curve_to(
                    point(px(x), px(y + h)),
                    point(px(x + w * 0.65), px(y + h * 0.80)),
                );
                fill.close();

                edge.move_to(point(px(x), px(y)));
                edge.curve_to(
                    point(px(x + w), px(y + h * 0.50)),
                    point(px(x + w * 0.65), px(y + h * 0.20)),
                );
                edge.curve_to(
                    point(px(x), px(y + h)),
                    point(px(x + w * 0.65), px(y + h * 0.80)),
                );
            }

            if let Ok(p) = fill.build() {
                window.paint_path(p, tail_fill);
            }
            if let Ok(p) = edge.build() {
                window.paint_path(p, tail_border);
            }
        },
    )
    .absolute()
    .top(px(12.0))
    .w(px(8.0))
    .h(px(12.0));

    let tail = if tail_on_left {
        tail.left(px(-7.0))
    } else {
        tail.right(px(-7.0))
    };

    div()
        .relative()
        .top(px(lift_y))
        .max_w(px(244.0))
        .py(px(9.0))
        .pl(px(if tail_on_left { 20.0 } else { 12.0 }))
        .pr(px(if tail_on_left { 12.0 } else { 20.0 }))
        .rounded(px(radius::BUBBLE))
        .bg(palette.material_tint.opacity(opacity))
        .border_1()
        .border_color(palette.hairline.opacity(opacity))
        .shadow(floating_shadows(opacity))
        .child(tail)
        .child(content)
}

/// Render `GuideInk` shapes (`Overlay.swift:133-200`) on a full-screen vector canvas.
pub fn render_guide_ink(inks: &[GuideInk]) -> impl IntoElement {
    let inks = inks.to_vec();
    canvas(
        move |_bounds, _window, _cx| (),
        move |bounds, _, window, _cx| {
            let ox = f32::from(bounds.origin.x);
            let oy = f32::from(bounds.origin.y);
            let shift = |x: f32, y: f32| point(px(ox + x), px(oy + y));

            for ink in &inks {
                let op = ink.opacity();
                if op <= 0.001 {
                    continue;
                }
                let col = ink.color.opacity(op);
                match ink.shape.as_str() {
                    "circle" => {
                        let cx = ox + ink.x + ink.w * 0.5;
                        let cy = oy + ink.y + ink.h * 0.5;
                        let rx = (ink.w * 0.5).max(8.0);
                        let ry = (ink.h * 0.5).max(8.0);
                        let pts: Vec<_> = (0..=40)
                            .map(|i| {
                                let a = (i as f32 / 40.0) * std::f32::consts::TAU;
                                point(px(cx + rx * a.cos()), px(cy + ry * a.sin()))
                            })
                            .collect();
                        let mut b = PathBuilder::stroke(px(3.0));
                        b.add_polygon(&pts, true);
                        if let Ok(p) = b.build() {
                            window.paint_path(p, col);
                        }
                    }
                    "highlight" => {
                        let pts = [
                            shift(ink.x - 3.0, ink.y - 3.0),
                            shift(ink.x + ink.w + 3.0, ink.y - 3.0),
                            shift(ink.x + ink.w + 3.0, ink.y + ink.h + 3.0),
                            shift(ink.x - 3.0, ink.y + ink.h + 3.0),
                        ];
                        let mut fill = PathBuilder::fill();
                        fill.add_polygon(&pts, true);
                        if let Ok(p) = fill.build() {
                            window.paint_path(p, ink.color.opacity(0.14 * op));
                        }
                        let mut st = PathBuilder::stroke(px(2.5));
                        st.add_polygon(&pts, true);
                        if let Ok(p) = st.build() {
                            window.paint_path(p, col);
                        }
                    }
                    "arrow" => {
                        if let Some((ex, ey)) = ink.end {
                            let angle = (ey - ink.y).atan2(ex - ink.x);
                            let head = 14.0_f32;
                            let mut line = PathBuilder::stroke(px(3.0));
                            line.move_to(shift(ink.x, ink.y));
                            line.line_to(shift(
                                ex - angle.cos() * head * 0.6,
                                ey - angle.sin() * head * 0.6,
                            ));
                            if let Ok(p) = line.build() {
                                window.paint_path(p, col);
                            }
                            let spread = std::f32::consts::PI / 7.0;
                            let mut tip = PathBuilder::fill();
                            tip.add_polygon(
                                &[
                                    shift(ex, ey),
                                    shift(
                                        ex - (angle - spread).cos() * head,
                                        ey - (angle - spread).sin() * head,
                                    ),
                                    shift(
                                        ex - (angle + spread).cos() * head,
                                        ey - (angle + spread).sin() * head,
                                    ),
                                ],
                                true,
                            );
                            if let Ok(p) = tip.build() {
                                window.paint_path(p, col);
                            }
                        }
                    }
                    _ => {
                        // Dashed inspect rect
                        let mut st = PathBuilder::stroke(px(2.0));
                        st.add_polygon(
                            &[
                                shift(ink.x, ink.y),
                                shift(ink.x + ink.w, ink.y),
                                shift(ink.x + ink.w, ink.y + ink.h),
                                shift(ink.x, ink.y + ink.h),
                            ],
                            true,
                        );
                        if let Ok(p) = st.build() {
                            window.paint_path(p, col);
                        }
                    }
                }
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}
