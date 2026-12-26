//! Confirm Pill matching exact macOS metrics (`BuddyViews.swift:197-270` & `BuddyModel.swift:168-221`):
//! - Height `34pt`, capsule, padding `6`, `22×22` countdown ring (`2.2pt` stroke,
//!   track `ink@0.12` / hover `hold@0.20`, progress `hold`), center integer `monoStrong`,
//!   summary `12pt semibold`, `"in N s"` `12pt`, `0.5×18` divider (`hairlineStrong`),
//!   `Cancel` (`22pt` capsule `ink@0.07`, Esc) and `Now` (`canopy` text, transparent, NO Return shortcut).
//! - Hover pauses countdown keeping remaining seconds.
//! - `0.5s` `approveSettle` guard: stray clicks/keys in the first 0.5s cannot approve `Now`.
//! - Fail-closed: timeout always denies.

use gpui::{
    Div, FontWeight, InteractiveElement, LineCap, LineJoin, ParentElement, PathBuilder, PathStyle,
    StatefulInteractiveElement, StrokeOptions, Styled, canvas, div, point, px,
};

use crate::theme::{Palette, floating_shadows, space, typography};

/// Minimum seconds after pill appearance before `Now` approval is accepted
/// (`BuddyModel.approveSettle = 0.5`).
pub const APPROVE_SETTLE_SECS: f32 = 0.5;

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum ConfirmOutcome {
    Pending,
    Confirmed,
    Denied,
    TimedOut,
}

#[derive(Clone, Debug)]
pub struct ConfirmPillState {
    pub id: String,
    pub summary: String,
    pub total_secs: f32,
    pub remaining_secs: f32,
    pub shown_secs: f32,
    pub hovered: bool,
    pub outcome: ConfirmOutcome,
}

impl ConfirmPillState {
    pub fn new(id: impl Into<String>, summary: impl Into<String>, total_secs: f32) -> Self {
        let total = total_secs.max(1.0);
        Self {
            id: id.into(),
            summary: summary.into(),
            total_secs: total,
            remaining_secs: total,
            shown_secs: 0.0,
            hovered: false,
            outcome: ConfirmOutcome::Pending,
        }
    }

    /// Fraction remaining (1.0 -> 0.0).
    pub fn progress(&self) -> f32 {
        (self.remaining_secs / self.total_secs).clamp(0.0, 1.0)
    }

    /// Advance countdown when not hovered. Fails closed (`TimedOut`) at zero.
    pub fn tick(&mut self, dt_secs: f32) {
        if self.outcome != ConfirmOutcome::Pending {
            return;
        }
        let dt = dt_secs.max(0.0);
        self.shown_secs += dt;
        if self.hovered {
            return;
        }
        self.remaining_secs = (self.remaining_secs - dt).max(0.0);
        if self.remaining_secs <= 0.0 {
            self.outcome = ConfirmOutcome::TimedOut;
        }
    }

    /// Attempt user approval (`Now`). Refused silently during the first `0.5s` settle window.
    pub fn try_confirm(&mut self) -> bool {
        if self.outcome != ConfirmOutcome::Pending || self.shown_secs < APPROVE_SETTLE_SECS {
            return false;
        }
        self.outcome = ConfirmOutcome::Confirmed;
        true
    }

    /// Denial always counts immediately (`Cancel` or `Esc`).
    pub fn deny(&mut self) {
        if self.outcome == ConfirmOutcome::Pending {
            self.outcome = ConfirmOutcome::Denied;
        }
    }

    pub fn is_pending(&self) -> bool {
        self.outcome == ConfirmOutcome::Pending
    }

    /// Estimated rendered width for centering under the Drop & Wayland input region.
    /// Intentionally slightly generous so `Cancel` and `Now` buttons are never clipped
    /// outside the Wayland `set_input_region` hitbox.
    pub fn estimated_width(&self) -> f32 {
        let summary_w = (self.summary.chars().count() as f32 * 8.4).min(244.0);
        (22.0 + 8.0 + summary_w + 8.0 + 48.0 + 8.0 + 1.0 + 8.0 + 64.0 + 8.0 + 50.0 + 24.0)
            .clamp(280.0, 510.0)
    }
}

/// Render the floating Confirm Pill (`34pt` capsule) matching `ConfirmPill` in `BuddyViews.swift`.
pub fn render_confirm_pill(
    state: &ConfirmPillState,
    palette: &Palette,
    on_hover: impl Fn(bool, &mut gpui::Window, &mut gpui::App) + 'static,
    on_cancel: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
    on_confirm: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
) -> gpui::Stateful<Div> {
    let pct = state.progress();
    let secs_int = state.remaining_secs.ceil().max(0.0) as u32;
    let track_color = if state.hovered {
        palette.hold.opacity(0.20)
    } else {
        palette.ink.opacity(0.12)
    };
    let progress_color = palette.hold;

    let ring = div()
        .relative()
        .w(px(22.0))
        .h(px(22.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            canvas(
                move |_bounds, _window, _cx| (),
                move |bounds, _, window, _cx| {
                    let cx = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
                    let cy = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
                    let r = 9.9_f32;
                    let segs = 32_usize;

                    let track_pts: Vec<_> = (0..=segs)
                        .map(|i| {
                            let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
                            point(px(cx + r * a.cos()), px(cy + r * a.sin()))
                        })
                        .collect();
                    let mut track = PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
                        line_width: 2.2,
                        line_cap: LineCap::Round,
                        line_join: LineJoin::Round,
                        ..Default::default()
                    }));
                    track.add_polygon(&track_pts, true);
                    if let Ok(p) = track.build() {
                        window.paint_path(p, track_color);
                    }

                    if pct > 0.005 {
                        let arc_segs = ((segs as f32) * pct).ceil().max(2.0) as usize;
                        let mut arc =
                            PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
                                line_width: 2.2,
                                line_cap: LineCap::Round,
                                line_join: LineJoin::Round,
                                ..Default::default()
                            }));
                        let start = -std::f32::consts::FRAC_PI_2;
                        let sweep = std::f32::consts::TAU * pct;
                        for i in 0..=arc_segs {
                            let t = i as f32 / arc_segs as f32;
                            let a = start + sweep * t;
                            let pt = point(px(cx + r * a.cos()), px(cy + r * a.sin()));
                            if i == 0 {
                                arc.move_to(pt);
                            } else {
                                arc.line_to(pt);
                            }
                        }
                        if let Ok(p) = arc.build() {
                            window.paint_path(p, progress_color);
                        }
                    }
                },
            )
            .absolute()
            .inset_0()
            .size_full(),
        )
        .child(
            div()
                .text_size(px(typography::MONO))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.ink)
                .child(secs_int.to_string()),
        );

    div()
        .id("confirm-pill")
        .on_hover(move |hovered, window, cx| on_hover(*hovered, window, cx))
        .h(px(34.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(space::S8))
        .px(px(6.0))
        .rounded_full()
        .bg(palette.material_tint)
        .border_1()
        .border_color(palette.hairline)
        .shadow(floating_shadows(1.0))
        .child(ring)
        .child(
            div()
                .max_w(px(240.0))
                .min_w_0()
                .whitespace_nowrap()
                .truncate()
                .text_size(px(typography::LABEL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.ink)
                .child(state.summary.clone()),
        )
        .child(
            div()
                .flex_shrink_0()
                .whitespace_nowrap()
                .text_size(px(typography::CALLOUT))
                .text_color(palette.ink2)
                .child(format!("in {secs_int} s")),
        )
        // 0.5x18 hairline divider
        .child(
            div()
                .w(px(1.0))
                .h(px(18.0))
                .flex_shrink_0()
                .bg(palette.hairline_strong),
        )
        // Cancel capsule (22pt height, ink@0.07 fill)
        .child(
            div()
                .id("confirm-cancel-btn")
                .cursor_pointer()
                .flex_shrink_0()
                .h(px(22.0))
                .px(px(9.0))
                .rounded_full()
                .bg(palette.ink.opacity(0.07))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(typography::LABEL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.ink)
                .on_click(move |_ev, window, cx| on_cancel(window, cx))
                .child("Cancel"),
        )
        // Now button (canopy text, transparent, NO Return shortcut)
        .child(
            div()
                .id("confirm-now-btn")
                .cursor_pointer()
                .flex_shrink_0()
                .h(px(22.0))
                .px(px(9.0))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(typography::LABEL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.canopy)
                .on_click(move |_ev, window, cx| on_confirm(window, cx))
                .child("Now"),
        )
}
