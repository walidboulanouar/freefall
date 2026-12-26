//! Shared macOS UI components ported 1:1 from `app/Sources/FreefallApp/Components.swift`:
//! `DropMark`, `Keycap`, `ModeSegments`, `StepGlyph`, `SectionHeader`,
//! `PrimaryButton`, `SecondaryButton`, `LinkButton`, `CanopySwitch`, `FormHeader`.

use gpui::{
    BoxShadow, Div, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement, LineCap,
    LineJoin, ParentElement, PathBuilder, PathStyle, Stateful, StatefulInteractiveElement,
    StrokeOptions, Styled, canvas, div, hsla, point, px, rgba,
};

use crate::icons::{IconKind, icon};
use crate::state::StepStatus;
use crate::theme::{InputMode, Palette, buddy, radius, typography};

/// The Drop as a brand mark matching `DropMark` in `Components.swift`.
/// Exact `DropShape` gradient fill + 1pt white@0.9 stroke (never an "F" in a circle).
pub fn render_drop_mark(size_px: f32, palette: &Palette) -> impl IntoElement {
    let c_hi = palette.canopy_hi;
    let c_mid = palette.canopy;
    let c_deep = palette.canopy_deep;
    let stroke_white = rgba(0xFFFFFFE6); // white@0.9

    canvas(
        move |_bounds, _window, _cx| (),
        move |bounds, _, window, _cx| {
            let k = f32::from(bounds.size.width) / buddy::SIZE;
            let ox = f32::from(bounds.origin.x);
            let oy = f32::from(bounds.origin.y);
            let pt = |x: f32, y: f32| point(px(ox + x * k), px(oy + y * k));

            let mut pts = Vec::with_capacity(32);
            pts.push(pt(3.0, 3.0));
            let cx = 16.0_f32;
            let cy = 16.0_f32;
            let r = 9.0_f32;
            let a0 = (7.34_f32 - cy).atan2(18.43_f32 - cx);
            let mut a1 = (18.43_f32 - cy).atan2(7.34_f32 - cx);
            if a1 < a0 {
                a1 += std::f32::consts::TAU;
            }
            for i in 0..=24 {
                let a = a0 + (a1 - a0) * (i as f32 / 24.0);
                pts.push(pt(cx + r * a.cos(), cy + r * a.sin()));
            }

            let mut fill = PathBuilder::fill();
            fill.add_polygon(&pts, true);
            if let Ok(p) = fill.build() {
                window.paint_path(p, c_mid);
            }

            // Subtle top-leading highlight & bottom-trailing shade matching LinearGradient
            let mut hi = PathBuilder::fill();
            let hi_pts: Vec<_> = (0..=14)
                .map(|i| {
                    let a = (i as f32 / 14.0) * std::f32::consts::TAU;
                    pt(12.5 + 5.0 * a.cos(), 12.2 + 4.2 * a.sin())
                })
                .collect();
            hi.add_polygon(&hi_pts, true);
            if let Ok(p) = hi.build() {
                window.paint_path(p, c_hi.opacity(0.45));
            }

            let mut deep = PathBuilder::fill();
            let deep_pts: Vec<_> = (0..=14)
                .map(|i| {
                    let a = (i as f32 / 14.0) * std::f32::consts::PI - 0.35;
                    pt(16.5 + 6.5 * a.cos(), 17.5 + 5.8 * a.sin())
                })
                .collect();
            deep.add_polygon(&deep_pts, true);
            if let Ok(p) = deep.build() {
                window.paint_path(p, c_deep.opacity(0.5));
            }

            let mut border = PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
                line_width: (1.0_f32).max(1.2 * k),
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            }));
            border.add_polygon(&pts, true);
            if let Ok(p) = border.build() {
                window.paint_path(p, stroke_white);
            }
        },
    )
    .w(px(size_px))
    .h(px(size_px))
    .flex_shrink_0()
}

/// Keycap badge matching `Keycap` in `Components.swift`.
pub fn render_keycap(text: &str, lit: bool, palette: &Palette) -> Div {
    div()
        .h(px(20.0))
        .px(px(6.0))
        .rounded(px(radius::KEYCAP))
        .bg(palette.surface)
        .border_1()
        .border_color(if lit {
            palette.canopy
        } else {
            palette.hairline_strong
        })
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .text_size(px(typography::MONO))
        .text_color(palette.ink2)
        .child(text.to_string())
}

/// 4-way macOS mode segmented control (`Dry-run | Background | Drive | Guide`)
/// matching `ModeSegments` in `Components.swift`.
pub fn render_mode_segments(
    id_prefix: &'static str,
    current: InputMode,
    drive_allowed: bool,
    palette: &Palette,
    on_select: impl Fn(InputMode, &mut gpui::Window, &mut gpui::App) + Clone + 'static,
) -> Div {
    let mut row = div()
        .w_full()
        .p(px(2.0))
        .rounded(px(9.0))
        .bg(palette.surface_sunken)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(2.0));

    for (idx, m) in InputMode::ALL.into_iter().enumerate() {
        let selected = current == m;
        let needs_unlock = m == InputMode::Drive && !drive_allowed;
        let cb = on_select.clone();

        let mut seg = div()
            .id((id_prefix, idx))
            .flex_1()
            .h(px(24.0))
            .rounded(px(radius::SEGMENT))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_size(px(12.0))
            .font_weight(if selected {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::NORMAL
            })
            .text_color(if needs_unlock {
                palette.ink2
            } else {
                palette.ink
            })
            .on_click(move |_ev, window, cx| cb(m, window, cx));

        if selected {
            seg = seg.bg(palette.surface).shadow(vec![BoxShadow {
                color: hsla(0.0, 0.0, 0.0, 0.08),
                offset: point(px(0.0), px(1.0)),
                blur_radius: px(1.5),
                spread_radius: px(0.0),
                inset: false,
            }]);
        }

        row = row.child(seg.child(m.title()));
    }

    row
}

/// 16pt status glyph for a step or task matching `StepGlyph` in `Components.swift`.
pub fn render_step_glyph(status: StepStatus, time: f32, palette: &Palette) -> Div {
    let base = div()
        .w(px(16.0))
        .h(px(16.0))
        .rounded_full()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center();

    match status {
        StepStatus::Done => base
            .bg(palette.canopy_soft)
            .child(icon(IconKind::Check, 9.0, palette.canopy)),
        StepStatus::Active => {
            let pulse = 0.5 + 0.5 * (time * 4.0).cos();
            base.bg(palette.canopy_soft).child(
                div()
                    .w(px(6.0))
                    .h(px(6.0))
                    .rounded_full()
                    .bg(palette.canopy.opacity(pulse)),
            )
        }
        StepStatus::Waiting => base.bg(palette.surface_sunken).child(
            div()
                .w(px(12.0))
                .h(px(12.0))
                .rounded_full()
                .border_2()
                .border_color(palette.hold),
        ),
        StepStatus::Todo => base.bg(palette.surface_sunken).child(
            div()
                .w(px(13.0))
                .h(px(13.0))
                .rounded_full()
                .border_1()
                .border_color(palette.ink3),
        ),
        StepStatus::Failed => base
            .bg(palette.cutaway.opacity(0.14))
            .child(icon(IconKind::Xmark, 8.5, palette.cutaway)),
    }
}

/// Section header matching `SectionHeader` in `Components.swift`.
pub fn render_section_header(
    text: &str,
    trailing: Option<gpui::AnyElement>,
    palette: &Palette,
) -> Div {
    let mut row = div()
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_size(px(typography::CAPTION))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.ink3)
                .child(text.to_string()),
        );
    if let Some(t) = trailing {
        row = row.child(t);
    }
    row
}

/// Form header matching `FormHeader` in `Components.swift`.
pub fn render_form_header(text: &str, palette: &Palette) -> Div {
    div()
        .text_size(px(typography::CAPTION))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.ink3)
        .child(text.to_string())
}

/// Primary Canopy gradient button matching `PrimaryButton` in `Components.swift`.
pub fn render_primary_button(
    id: impl Into<ElementId>,
    label: impl Into<String>,
    enabled: bool,
    palette: &Palette,
    on_click: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    let mut btn = div()
        .id(id)
        .h(px(28.0))
        .px(px(12.0))
        .rounded(px(radius::BUTTON))
        .bg(palette.primary_button_gradient(false))
        .shadow(vec![BoxShadow {
            color: palette.canopy.opacity(0.35),
            offset: point(px(0.0), px(2.0)),
            blur_radius: px(4.0),
            spread_radius: px(0.0),
            inset: false,
        }])
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(gpui::white())
        .opacity(if enabled { 1.0 } else { 0.45 });

    if enabled {
        btn = btn
            .cursor_pointer()
            .on_click(move |_ev, window, cx| on_click(window, cx));
    }
    btn.child(label.into())
}

/// Secondary bordered surface button matching `SecondaryButton` in `Components.swift`.
pub fn render_secondary_button(
    id: impl Into<ElementId>,
    label: impl Into<String>,
    enabled: bool,
    palette: &Palette,
    on_click: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    let mut btn = div()
        .id(id)
        .h(px(28.0))
        .px(px(12.0))
        .rounded(px(radius::BUTTON))
        .bg(palette.surface)
        .border_1()
        .border_color(palette.hairline_strong)
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.ink)
        .opacity(if enabled { 1.0 } else { 0.45 });

    if enabled {
        btn = btn
            .cursor_pointer()
            .on_click(move |_ev, window, cx| on_click(window, cx));
    }
    btn.child(label.into())
}

/// Plain text link button matching `LinkButton` in `Components.swift`.
pub fn render_link_button(
    id: impl Into<ElementId>,
    label: impl Into<String>,
    color: Hsla,
    on_click: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .cursor_pointer()
        .text_size(px(typography::CALLOUT))
        .text_color(color)
        .on_click(move |_ev, window, cx| on_click(window, cx))
        .child(label.into())
}

/// Canopy-tinted toggle switch (`32×19` capsule, `17×17` white thumb) matching `CanopySwitch`.
pub fn render_canopy_switch(
    id: impl Into<ElementId>,
    is_on: bool,
    disabled: bool,
    palette: &Palette,
    on_toggle: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    let track = if is_on {
        palette.canopy
    } else {
        palette.ink.opacity(0.14)
    };

    let mut sw = div()
        .id(id)
        .w(px(32.0))
        .h(px(19.0))
        .p(px(1.0))
        .rounded_full()
        .bg(track)
        .flex()
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .opacity(if disabled { 0.45 } else { 1.0 });

    if is_on {
        sw = sw.justify_end();
    } else {
        sw = sw.justify_start();
    }

    if !disabled {
        sw = sw
            .cursor_pointer()
            .on_click(move |_ev, window, cx| on_toggle(window, cx));
    }

    sw.child(
        div()
            .w(px(17.0))
            .h(px(17.0))
            .rounded_full()
            .bg(gpui::white())
            .shadow(vec![BoxShadow {
                color: hsla(0.0, 0.0, 0.0, 0.22),
                offset: point(px(0.0), px(0.5)),
                blur_radius: px(1.5),
                spread_radius: px(0.0),
                inset: false,
            }]),
    )
}

/// Duration formatter matching `formatDuration` in `Components.swift:188`.
pub fn format_duration(s: f64) -> String {
    if s < 10.0 {
        format!("{s:.1} s")
    } else if s < 60.0 {
        format!("{s:.0} s")
    } else if s < 3600.0 {
        format!("{:.0} min", s / 60.0)
    } else {
        format!("{:.0} h", s / 3600.0)
    }
}

/// Elapsed mm:ss formatter matching `PopoverView.elapsed`.
pub fn format_elapsed(s: f64) -> String {
    let total = s.max(0.0) as u64;
    format!("{}:{:02}", total / 60, total % 60)
}

/// Relative time formatter matching `PopoverView.ago`.
pub fn format_ago(started_epoch_secs: f64, now_epoch_secs: f64) -> String {
    let s = (now_epoch_secs - started_epoch_secs).max(0.0);
    if s < 3600.0 {
        format!("{} m", ((s / 60.0) as u64).max(1))
    } else if s < 86400.0 {
        format!("{} h", (s / 3600.0) as u64)
    } else {
        format!("{} d", (s / 86400.0) as u64)
    }
}
