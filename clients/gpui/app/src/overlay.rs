//! Full Freefall overlay canvas matching exact macOS metrics from
//! `DrawLayer.swift`, `DrawOverlay.swift`, and `DrawGeometry.swift`, WHILE
//! PRESERVING our unique Linux staggered real-time draw-on animations:
//! - Arc-length `slice_polyline` real-time draw-on + active glowing drawing tip!
//! - Smooth Catmull-Rom Bezier curves for `Stroke`, `Pen`, `Marker`.
//! - Exact up-arcing `arrowControl` + `headCorners` (`spread = π/7`) with pop-in head.
//! - Dashed connector line + 6pt target dot for `NoteCard` and `AnswerCard`.
//! - Full Markdown `AnswerBlock::parse` in `AnswerCard` (headings, paragraphs,
//!   colored bullets, numbered circle badges, fenced code blocks, rules, scroll,
//!   `"Copy"` -> `"Copied"` state, icon-only `"×"` close, click card to dismiss).
//! - Smart `label_anchor` and `place_card` viewport clamping.
//! - Per-drawing lifetime (`6.0s` + `0.8s` fade-out, or `keep`), `@id` replacement,
//!   24 on screen / 8 kept limits via `freefall_gpui_draw::OverlayState`.

use std::collections::HashSet;

use freefall_gpui_draw::{
    AnswerTarget, ArrowTarget, BoundsTarget, CircleTarget, DrawCommand, Drawing, OverlayState,
    Rgba, Target,
};
use gpui::{
    BoxShadow, ClipboardItem, Div, FontWeight, Hsla, InteractiveElement, LineCap, LineJoin,
    ParentElement, PathBuilder, PathStyle, Pixels, Point, StatefulInteractiveElement,
    StrokeOptions, Styled, canvas, div, hsla, point, px, rgb, rgba,
};

use crate::icons::{IconKind, icon};
use crate::theme::{Palette, floating_shadows, radius, space, typography};

/// Markdown blocks matching `AnswerBlock` in `DrawGeometry.swift:499-547`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnswerBlock {
    Heading { level: u8, text: String },
    Paragraph(String),
    Bullet(String),
    Numbered { n: u32, text: String },
    Code(String),
    Rule,
}

impl AnswerBlock {
    pub fn parse(text: &str) -> Vec<Self> {
        let mut out = Vec::new();
        let mut para: Vec<String> = Vec::new();
        let mut code: Option<Vec<String>> = None;

        let flush = |para: &mut Vec<String>, out: &mut Vec<Self>| {
            if !para.is_empty() {
                out.push(Self::Paragraph(para.join(" ")));
                para.clear();
            }
        };

        for raw in text.replace("\r\n", "\n").split('\n') {
            let line = raw.trim();
            if line.starts_with("```") {
                if let Some(c) = code.take() {
                    out.push(Self::Code(c.join("\n")));
                } else {
                    flush(&mut para, &mut out);
                    code = Some(Vec::new());
                }
                continue;
            }
            if let Some(c) = code.as_mut() {
                c.push(raw.to_string());
                continue;
            }
            if line.is_empty() {
                flush(&mut para, &mut out);
                continue;
            }
            if line == "---" || line == "***" {
                flush(&mut para, &mut out);
                out.push(Self::Rule);
            } else if let Some(rest) = line.strip_prefix("### ") {
                flush(&mut para, &mut out);
                out.push(Self::Heading {
                    level: 3,
                    text: rest.trim().to_string(),
                });
            } else if let Some(rest) = line.strip_prefix("## ") {
                flush(&mut para, &mut out);
                out.push(Self::Heading {
                    level: 2,
                    text: rest.trim().to_string(),
                });
            } else if let Some(rest) = line.strip_prefix("# ") {
                flush(&mut para, &mut out);
                out.push(Self::Heading {
                    level: 1,
                    text: rest.trim().to_string(),
                });
            } else if let Some(rest) = line
                .strip_prefix("- ")
                .or_else(|| line.strip_prefix("* "))
                .or_else(|| line.strip_prefix("• "))
            {
                flush(&mut para, &mut out);
                out.push(Self::Bullet(rest.trim().to_string()));
            } else if let Some((num, rest)) = parse_numbered_prefix(line) {
                flush(&mut para, &mut out);
                out.push(Self::Numbered {
                    n: num,
                    text: rest.to_string(),
                });
            } else {
                para.push(line.to_string());
            }
        }
        if let Some(c) = code {
            out.push(Self::Code(c.join("\n")));
        }
        flush(&mut para, &mut out);
        out
    }
}

fn parse_numbered_prefix(line: &str) -> Option<(u32, &str)> {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() && i < 3 {
        i += 1;
    }
    if i == 0 || i + 1 >= bytes.len() {
        return None;
    }
    if (bytes[i] == b'.' || bytes[i] == b')') && bytes[i + 1] == b' ' {
        let n = line[..i].parse::<u32>().ok()?;
        return Some((n, line[i + 2..].trim()));
    }
    None
}

/// Convert `freefall_gpui_draw::Rgba` to GPUI `Hsla`.
pub fn rgba_to_hsla(c: Rgba) -> Hsla {
    let [r, g, b, a] = c.to_f32_array();
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    if (max - min).abs() < f32::EPSILON {
        return hsla(0.0, 0.0, l, a);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - r).abs() < f32::EPSILON {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if (max - g).abs() < f32::EPSILON {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } / 6.0;
    hsla(h, s, l, a)
}

/// Concrete positioned overlay shape ready for rendering + staggered animation.
#[derive(Clone, Debug)]
pub struct RenderedDrawing {
    pub uid: u64,
    pub id: Option<String>,
    pub created_at: f64,
    pub opacity: f32,
    pub kind: DrawVisual,
}

#[derive(Clone, Debug)]
pub enum DrawVisual {
    Box {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: Hsla,
        width: f32,
        highlight: bool,
        label: Option<String>,
    },
    Circle {
        cx: f32,
        cy: f32,
        r: f32,
        color: Hsla,
        width: f32,
        label: Option<String>,
    },
    Ellipse {
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        color: Hsla,
        width: f32,
        label: Option<String>,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: Hsla,
        width: f32,
    },
    Arrow {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        straight: bool,
        color: Hsla,
        width: f32,
        label: Option<String>,
    },
    Stroke {
        points: Vec<(f32, f32)>,
        color: Hsla,
        width: f32,
    },
    Marker {
        points: Vec<(f32, f32)>,
        color: Hsla,
        width: f32,
    },
    Step {
        number: u32,
        x: f32,
        y: f32,
        color: Hsla,
        label: Option<String>,
    },
    Label {
        text: String,
        x: f32,
        y: f32,
        color: Hsla,
    },
    Card {
        body: String,
        anchor: (f32, f32),
        color: Hsla,
    },
    Text {
        text: String,
        x: f32,
        y: f32,
        color: Hsla,
    },
    Answer {
        body: String,
        anchor: Option<(f32, f32)>,
        color: Hsla,
    },
}

/// Apply an `x-draw` command line (rescaling coordinates from frame -> display space)
/// directly onto `OverlayState`.
pub fn apply_scaled_draw_line(
    board: &mut OverlayState,
    line: &str,
    now: f64,
    sx: f32,
    sy: f32,
) -> Result<(), String> {
    let mut parsed = freefall_gpui_draw::parse_line(line).map_err(|e| e.to_string())?;
    let sx = sx as f64;
    let sy = sy as f64;
    let avg = (sx + sy) * 0.5;
    if (sx - 1.0).abs() > 0.001 || (sy - 1.0).abs() > 0.001 {
        match &mut parsed.command {
            DrawCommand::Box {
                target: BoundsTarget::Rect(r),
                ..
            }
            | DrawCommand::Ellipse {
                target: BoundsTarget::Rect(r),
                ..
            }
            | DrawCommand::EraseRect { rect: r } => {
                r.x *= sx;
                r.y *= sy;
                r.w *= sx;
                r.h *= sy;
            }
            DrawCommand::Circle {
                target: CircleTarget::Center { x, y, r },
                ..
            } => {
                *x *= sx;
                *y *= sy;
                *r *= avg;
            }
            DrawCommand::Line { from, to }
            | DrawCommand::Arrow {
                target: ArrowTarget::Coords { from, to },
                ..
            } => {
                from.x *= sx;
                from.y *= sy;
                to.x *= sx;
                to.y *= sy;
            }
            DrawCommand::Stroke { points } => {
                for p in points {
                    p.x *= sx;
                    p.y *= sy;
                }
            }
            DrawCommand::Pen { start, deltas } | DrawCommand::Marker { start, deltas } => {
                start.x *= sx;
                start.y *= sy;
                for d in deltas {
                    d.x *= sx;
                    d.y *= sy;
                }
            }
            DrawCommand::Step {
                target: Target::Point(p),
                ..
            }
            | DrawCommand::Label {
                target: Target::Point(p),
                ..
            }
            | DrawCommand::Card {
                target: Target::Point(p),
                ..
            }
            | DrawCommand::Text { pos: p, .. }
            | DrawCommand::Point { pos: p, .. }
            | DrawCommand::Answer {
                target: AnswerTarget::Point(p),
                ..
            } => {
                p.x *= sx;
                p.y *= sy;
            }
            _ => {}
        }
    }
    board.apply(parsed, now).map(|_| ()).map_err(|e| e.to_string())
}

/// Convert `OverlayState` drawings into concrete visual primitives at timestamp `now`.
pub fn build_rendered_drawings(board: &OverlayState, now: f64) -> Vec<RenderedDrawing> {
    let mut out = Vec::with_capacity(board.drawings().len());
    for d in board.drawings() {
        let opacity = d.opacity(now, board.fade_out_secs()) as f32;
        if opacity <= 0.001 {
            continue;
        }
        if let Some(kind) = drawing_to_visual(d) {
            out.push(RenderedDrawing {
                uid: d.uid,
                id: d.id.clone(),
                created_at: d.created_at,
                opacity,
                kind,
            });
        }
    }
    out
}

fn drawing_to_visual(d: &Drawing) -> Option<DrawVisual> {
    let color = rgba_to_hsla(d.color);
    let w = d.width as f32;
    match &d.command {
        DrawCommand::Box {
            target: BoundsTarget::Rect(r),
            label,
        } => Some(DrawVisual::Box {
            x: r.x as f32,
            y: r.y as f32,
            w: r.w as f32,
            h: r.h as f32,
            color,
            width: w,
            highlight: true,
            label: label.clone(),
        }),
        DrawCommand::Circle {
            target: CircleTarget::Center { x, y, r },
            label,
        } => Some(DrawVisual::Circle {
            cx: *x as f32,
            cy: *y as f32,
            r: *r as f32,
            color,
            width: w,
            label: label.clone(),
        }),
        DrawCommand::Ellipse {
            target: BoundsTarget::Rect(r),
            label,
        } => Some(DrawVisual::Ellipse {
            cx: (r.x + r.w * 0.5) as f32,
            cy: (r.y + r.h * 0.5) as f32,
            rx: (r.w * 0.5) as f32,
            ry: (r.h * 0.5) as f32,
            color,
            width: w,
            label: label.clone(),
        }),
        DrawCommand::Line { from, to } => Some(DrawVisual::Line {
            x1: from.x as f32,
            y1: from.y as f32,
            x2: to.x as f32,
            y2: to.y as f32,
            color,
            width: w,
        }),
        DrawCommand::Arrow {
            target: ArrowTarget::Coords { from, to },
            label,
        } => Some(DrawVisual::Arrow {
            x1: from.x as f32,
            y1: from.y as f32,
            x2: to.x as f32,
            y2: to.y as f32,
            straight: d.straight,
            color,
            width: if (d.width - 3.0).abs() < 0.01 { 3.5 } else { w },
            label: label.clone(),
        }),
        DrawCommand::Stroke { points } => Some(DrawVisual::Stroke {
            points: points.iter().map(|p| (p.x as f32, p.y as f32)).collect(),
            color,
            width: if (d.width - 3.0).abs() < 0.01 { 3.5 } else { w },
        }),
        DrawCommand::Pen { start, deltas } => {
            let mut pts = vec![(start.x as f32, start.y as f32)];
            let (mut cx, mut cy) = (start.x as f32, start.y as f32);
            for delta in deltas {
                cx += delta.x as f32;
                cy += delta.y as f32;
                pts.push((cx, cy));
            }
            Some(DrawVisual::Stroke {
                points: pts,
                color,
                width: if (d.width - 3.0).abs() < 0.01 { 3.5 } else { w },
            })
        }
        DrawCommand::Marker { start, deltas } => {
            let mut pts = vec![(start.x as f32, start.y as f32)];
            let (mut cx, mut cy) = (start.x as f32, start.y as f32);
            for delta in deltas {
                cx += delta.x as f32;
                cy += delta.y as f32;
                pts.push((cx, cy));
            }
            Some(DrawVisual::Marker {
                points: pts,
                color,
                width: if (d.width - 3.0).abs() < 0.01 { 16.0 } else { w },
            })
        }
        DrawCommand::Step {
            k,
            target: Target::Point(p),
            label,
        } => Some(DrawVisual::Step {
            number: *k as u32,
            x: p.x as f32,
            y: p.y as f32,
            color,
            label: label.clone(),
        }),
        DrawCommand::Label {
            target: Target::Point(p),
            text,
        } => Some(DrawVisual::Label {
            text: text.clone(),
            x: p.x as f32,
            y: p.y as f32,
            color,
        }),
        DrawCommand::Card {
            target: Target::Point(p),
            text,
        } => Some(DrawVisual::Card {
            body: text.clone(),
            anchor: (p.x as f32, p.y as f32),
            color,
        }),
        DrawCommand::Text { pos, text } => Some(DrawVisual::Text {
            text: text.clone(),
            x: pos.x as f32,
            y: pos.y as f32,
            color,
        }),
        DrawCommand::Answer { target, markdown } => {
            let anchor = match target {
                AnswerTarget::Point(p) => Some((p.x as f32, p.y as f32)),
                _ => None,
            };
            Some(DrawVisual::Answer {
                body: markdown.clone(),
                anchor,
                color,
            })
        }
        DrawCommand::Point { pos, label } => Some(DrawVisual::Circle {
            cx: pos.x as f32,
            cy: pos.y as f32,
            r: 14.0,
            color,
            width: 3.0,
            label: label.clone(),
        }),
        _ => None,
    }
}

/// Exact macOS `OverlayGeometry.placeCard` (`DrawGeometry.swift:445-462`).
pub fn place_card(
    w: f32,
    h: f32,
    anchor: Option<(f32, f32)>,
    vp: (f32, f32),
    margin: f32,
    top_inset: f32,
) -> (f32, f32) {
    let min_x = margin;
    let min_y = top_inset;
    let max_x = (vp.0 - margin).max(min_x + w);
    let max_y = (vp.1 - margin).max(min_y + h);

    let (mut x, mut y) = if let Some((ax, ay)) = anchor {
        let right = (ax + 14.0, ay);
        let left = (ax - 14.0 - w, ay);
        let below = (ax, ay + 14.0);
        if right.0 >= min_x && right.0 + w <= max_x {
            right
        } else if left.0 >= min_x && left.0 + w <= max_x {
            left
        } else {
            below
        }
    } else {
        (max_x - w, min_y)
    };
    x = x.clamp(min_x, (max_x - w).max(min_x));
    y = y.clamp(min_y, (max_y - h).max(min_y));
    (x, y)
}

/// Interactive input rects of current overlay cards/answers for Wayland `set_input_region`.
pub fn interactive_card_rects(
    items: &[RenderedDrawing],
    vp: (f32, f32),
) -> Vec<(i32, i32, i32, i32)> {
    let mut rects = Vec::new();
    for item in items {
        match &item.kind {
            DrawVisual::Answer { anchor, .. } => {
                let (x, y) = place_card(380.0, 260.0, *anchor, vp, 16.0, 48.0);
                rects.push((x as i32, y as i32, 380, 420));
            }
            DrawVisual::Card { anchor, .. } => {
                let (x, y) = place_card(260.0, 100.0, Some(*anchor), vp, 8.0, 8.0);
                rects.push((x as i32, y as i32, 260, 140));
            }
            _ => {}
        }
    }
    rects
}

// =============================================================================
// Geometry & Real-Time Draw-On Animation Helpers (Linux Unique Animations!)
// =============================================================================

fn rounded_rect_points(x: f32, y: f32, w: f32, h: f32, r: f32) -> Vec<Point<Pixels>> {
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    let mut pts = Vec::with_capacity(29);
    let corners = [
        (x + w - r, y + r, -std::f32::consts::FRAC_PI_2, 0.0),
        (x + w - r, y + h - r, 0.0, std::f32::consts::FRAC_PI_2),
        (x + r, y + h - r, std::f32::consts::FRAC_PI_2, std::f32::consts::PI),
        (x + r, y + r, std::f32::consts::PI, 3.0 * std::f32::consts::FRAC_PI_2),
    ];
    for (cx, cy, a0, a1) in corners {
        for i in 0..=6 {
            let a = a0 + (a1 - a0) * (i as f32 / 6.0);
            pts.push(point(px(cx + r * a.cos()), px(cy + r * a.sin())));
        }
    }
    if let Some(&first) = pts.first() {
        pts.push(first);
    }
    pts
}

/// Circle/ellipse starting at 12 o'clock (`-π/2`), matching `DrawLayer.swift:128`.
fn ellipse_points(cx: f32, cy: f32, rx: f32, ry: f32, segs: usize) -> Vec<Point<Pixels>> {
    (0..=segs)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + (i as f32 / segs as f32) * std::f32::consts::TAU;
            point(px(cx + rx * a.cos()), px(cy + ry * a.sin()))
        })
        .collect()
}

/// Exact `DrawGeometry.arrowControl` (`DrawGeometry.swift:140-149`).
fn arrow_control(a: (f32, f32), b: (f32, f32), straight: bool) -> Option<(f32, f32)> {
    if straight {
        return None;
    }
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let d = (dx * dx + dy * dy).sqrt();
    if d <= 1.0 {
        return None;
    }
    let mut nx = -dy / d;
    let mut ny = dx / d;
    if ny > 0.0 || (ny == 0.0 && nx > 0.0) {
        nx = -nx;
        ny = -ny;
    }
    let bend = (d * 0.2).min(80.0);
    Some(((a.0 + b.0) * 0.5 + nx * bend, (a.1 + b.1) * 0.5 + ny * bend))
}

fn quadratic_points(
    p0: Point<Pixels>,
    ctrl: Point<Pixels>,
    p2: Point<Pixels>,
    segs: usize,
) -> Vec<Point<Pixels>> {
    let (x0, y0) = (f32::from(p0.x), f32::from(p0.y));
    let (cx, cy) = (f32::from(ctrl.x), f32::from(ctrl.y));
    let (x2, y2) = (f32::from(p2.x), f32::from(p2.y));
    (0..=segs)
        .map(|i| {
            let t = i as f32 / segs as f32;
            let mt = 1.0 - t;
            point(
                px(mt * mt * x0 + 2.0 * mt * t * cx + t * t * x2),
                px(mt * mt * y0 + 2.0 * mt * t * cy + t * t * y2),
            )
        })
        .collect()
}

/// Exact Catmull-Rom smoothing (`Smooth.segments` in `DrawGeometry.swift:166-184`)
/// sampled smoothly into polyline points for `Stroke`, `Pen`, `Marker`.
fn catmull_rom_points(raw: &[(f32, f32)], ox: f32, oy: f32) -> Vec<Point<Pixels>> {
    if raw.len() < 2 {
        return raw.iter().map(|(x, y)| point(px(ox + x), px(oy + y))).collect();
    }
    let mut out = Vec::with_capacity(raw.len() * 8);
    out.push(point(px(ox + raw[0].0), px(oy + raw[0].1)));
    let steps = 8usize;
    for i in 0..(raw.len() - 1) {
        let p0 = raw[i.saturating_sub(1)];
        let p1 = raw[i];
        let p2 = raw[i + 1];
        let p3 = raw[(i + 2).min(raw.len() - 1)];
        let c1 = (p1.0 + (p2.0 - p0.0) / 6.0, p1.1 + (p2.1 - p0.1) / 6.0);
        let c2 = (p2.0 - (p3.0 - p1.0) / 6.0, p2.1 - (p3.1 - p1.1) / 6.0);
        for s in 1..=steps {
            let t = s as f32 / steps as f32;
            let mt = 1.0 - t;
            let x = mt.powi(3) * p1.0
                + 3.0 * mt * mt * t * c1.0
                + 3.0 * mt * t * t * c2.0
                + t.powi(3) * p2.0;
            let y = mt.powi(3) * p1.1
                + 3.0 * mt * mt * t * c1.1
                + 3.0 * mt * t * t * c2.1
                + t.powi(3) * p2.1;
            out.push(point(px(ox + x), px(oy + y)));
        }
    }
    out
}

fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

fn ease_out_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    const C1: f32 = 1.70158;
    const C3: f32 = C1 + 1.0;
    1.0 + C3 * (t - 1.0).powi(3) + C1 * (t - 1.0).powi(2)
}

fn item_progress(created_at: f64, now: f64, index: usize, duration: f32) -> f32 {
    let age = (now - created_at).max(0.0) as f32;
    let stagger = ((index as f32) * 0.05).min(0.35);
    ((age - stagger) / duration.max(0.05)).clamp(0.0, 1.0)
}

/// Slice polyline by arc length for real-time Linux draw-on animation + active glowing tip.
fn slice_polyline(
    pts: &[Point<Pixels>],
    progress: f32,
) -> (Vec<Point<Pixels>>, Option<Point<Pixels>>) {
    let p = progress.clamp(0.0, 1.0);
    if pts.len() < 2 || p <= 0.0 {
        return (Vec::new(), None);
    }
    if p >= 1.0 {
        return (pts.to_vec(), None);
    }

    let mut total = 0.0_f32;
    let mut seg_lens = Vec::with_capacity(pts.len() - 1);
    for w in pts.windows(2) {
        let dx = f32::from(w[1].x) - f32::from(w[0].x);
        let dy = f32::from(w[1].y) - f32::from(w[0].y);
        let len = (dx * dx + dy * dy).sqrt();
        seg_lens.push(len);
        total += len;
    }
    if total <= 0.001 {
        return (pts.to_vec(), None);
    }

    let target = total * p;
    let mut accum = 0.0_f32;
    let mut out = Vec::with_capacity(pts.len() + 1);
    out.push(pts[0]);

    for (i, &seg) in seg_lens.iter().enumerate() {
        let a = pts[i];
        let b = pts[i + 1];
        if accum + seg >= target {
            let local_t = if seg > 0.0001 {
                ((target - accum) / seg).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let tip = point(
                px(f32::from(a.x) + (f32::from(b.x) - f32::from(a.x)) * local_t),
                px(f32::from(a.y) + (f32::from(b.y) - f32::from(a.y)) * local_t),
            );
            out.push(tip);
            return (out, Some(tip));
        }
        out.push(b);
        accum += seg;
    }

    (out, None)
}

/// Unique Linux live drawing-tip spark while a stroke animates on.
fn paint_draw_tip(window: &mut gpui::Window, tip: Point<Pixels>, color: Hsla, width: f32) {
    let cx = f32::from(tip.x);
    let cy = f32::from(tip.y);
    let halo_r = (width * 1.45).max(4.5);
    let core_r = (width * 0.65).max(2.2);

    let mut halo = PathBuilder::fill();
    halo.add_polygon(&ellipse_points(cx, cy, halo_r, halo_r, 12), true);
    if let Ok(p) = halo.build() {
        window.paint_path(p, color.opacity(0.65));
    }

    let mut core = PathBuilder::fill();
    core.add_polygon(&ellipse_points(cx, cy, core_r, core_r, 10), true);
    if let Ok(p) = core.build() {
        window.paint_path(p, hsla(0.0, 0.0, 1.0, 0.95));
    }
}

fn round_stroke(width: f32) -> PathBuilder {
    PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
        line_width: width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    }))
}

/// Exact 3-pass Freefall stroke matching `DrawLayer.swift:247-252`:
/// 1. Glow: `color@0.55`, width `w + 5`
/// 2. Dark halo: `black@0.28`, width `w + 2.5`
/// 3. Main: `color`, width `w`
fn paint_three_pass_polygon(
    window: &mut gpui::Window,
    pts: &[Point<Pixels>],
    closed: bool,
    color: Hsla,
    width: f32,
    alpha: f32,
) {
    if pts.len() < 2 {
        return;
    }
    let mut glow = round_stroke(width + 5.0);
    glow.add_polygon(pts, closed);
    if let Ok(p) = glow.build() {
        window.paint_path(p, color.opacity(0.55 * 0.45 * alpha));
    }

    let mut halo = round_stroke(width + 2.5);
    halo.add_polygon(pts, closed);
    if let Ok(p) = halo.build() {
        window.paint_path(p, hsla(0.0, 0.0, 0.0, 0.28 * alpha));
    }

    let mut main = round_stroke(width);
    main.add_polygon(pts, closed);
    if let Ok(p) = main.build() {
        window.paint_path(p, color.opacity(alpha));
    }
}

/// Dashed connector line + 6pt target dot (`DrawLayer.swift:358-372`).
fn paint_connector(
    window: &mut gpui::Window,
    ox: f32,
    oy: f32,
    card_rect: (f32, f32, f32, f32),
    target: (f32, f32),
    color: Hsla,
    alpha: f32,
) {
    let cx = card_rect.0 + card_rect.2 * 0.5;
    let cy = card_rect.1 + card_rect.3 * 0.5;
    let dx = target.0 - cx;
    let dy = target.1 - cy;
    let tx = if dx.abs() < 0.001 {
        f32::INFINITY
    } else {
        (card_rect.2 * 0.5) / dx.abs()
    };
    let ty = if dy.abs() < 0.001 {
        f32::INFINITY
    } else {
        (card_rect.3 * 0.5) / dy.abs()
    };
    let t = tx.min(ty).min(1.0);
    let from = (cx + dx * t, cy + dy * t);
    let dist = ((target.0 - from.0).powi(2) + (target.1 - from.1).powi(2)).sqrt();
    if dist <= 12.0 {
        return;
    }
    let ux = (target.0 - from.0) / dist;
    let uy = (target.1 - from.1) / dist;
    let mut s = 0.0_f32;
    while s < dist {
        let end_s = (s + 4.0).min(dist);
        let mut seg = round_stroke(1.5);
        seg.move_to(point(px(ox + from.0 + ux * s), px(oy + from.1 + uy * s)));
        seg.line_to(point(
            px(ox + from.0 + ux * end_s),
            px(oy + from.1 + uy * end_s),
        ));
        if let Ok(p) = seg.build() {
            window.paint_path(p, color.opacity(0.8 * alpha));
        }
        s += 8.0;
    }
    let mut dot = PathBuilder::fill();
    dot.add_polygon(&ellipse_points(ox + target.0, oy + target.1, 3.0, 3.0, 12), true);
    if let Ok(p) = dot.build() {
        window.paint_path(p, color.opacity(0.8 * alpha));
    }
}

/// Smart label anchor beside shape when room on screen, else below/above (`DrawMetrics.labelAnchor`).
fn smart_label_pos(
    rect: (f32, f32, f32, f32),
    text: &str,
    vp: (f32, f32),
) -> (f32, f32) {
    let est_w = (text.chars().count() as f32 * 7.2 + 40.0).min(300.0);
    let est_h = 24.0_f32;
    let side_x = rect.0 + rect.2 + 10.0;
    let side_y = rect.1 + rect.3 * 0.5 - est_h * 0.5;
    if side_x + est_w <= vp.0 - 8.0 {
        return (side_x, side_y.clamp(8.0, (vp.1 - est_h - 8.0).max(8.0)));
    }
    let below_x = (rect.0 + rect.2 * 0.5 - est_w * 0.5).clamp(8.0, (vp.0 - est_w - 8.0).max(8.0));
    let below_y = rect.1 + rect.3 + 8.0;
    if below_y + est_h + 8.0 <= vp.1 {
        return (below_x, below_y);
    }
    (below_x, (rect.1 - est_h - 8.0).max(8.0))
}

/// Render all overlay drawings (vector canvas + rich label/step/card/answer elements)
/// preserving real-time Linux draw-on animations and full macOS visual parity.
#[allow(clippy::too_many_arguments)]
pub fn render_overlay(
    items: &[RenderedDrawing],
    now: f64,
    vp: (f32, f32),
    copied_answers: &HashSet<u64>,
    palette: &Palette,
    on_dismiss: impl Fn(u64, &mut gpui::Window, &mut gpui::App) + Clone + 'static,
    on_copied: impl Fn(u64, &mut gpui::Window, &mut gpui::App) + Clone + 'static,
) -> Div {
    let vector_items = items.to_vec();

    let vector_layer = canvas(
        move |_bounds, _window, _cx| (),
        move |bounds, _, window, _cx| {
            let ox = f32::from(bounds.origin.x);
            let oy = f32::from(bounds.origin.y);
            let shift = |x: f32, y: f32| point(px(ox + x), px(oy + y));

            for (idx, item) in vector_items.iter().enumerate() {
                let alpha = item.opacity;
                match &item.kind {
                    DrawVisual::Box {
                        x,
                        y,
                        w,
                        h,
                        color,
                        width,
                        highlight,
                        ..
                    } => {
                        let p = ease_out_cubic(item_progress(item.created_at, now, idx, 0.42));
                        if p <= 0.001 {
                            continue;
                        }
                        let r = (w.min(*h) / 3.0).min(8.0);
                        let pts = rounded_rect_points(ox + *x, oy + *y, *w, *h, r);
                        if *highlight {
                            let fill_k = ((p - 0.30) / 0.70).clamp(0.0, 1.0);
                            if fill_k > 0.0 {
                                let mut fill = PathBuilder::fill();
                                fill.add_polygon(&pts, true);
                                if let Ok(path) = fill.build() {
                                    window.paint_path(path, color.opacity(0.08 * fill_k * alpha));
                                }
                            }
                        }
                        let (sliced, tip) = slice_polyline(&pts, p);
                        paint_three_pass_polygon(window, &sliced, p >= 1.0, *color, *width, alpha);
                        if let Some(tip_pt) = tip {
                            paint_draw_tip(window, tip_pt, *color, *width);
                        }
                    }
                    DrawVisual::Circle {
                        cx,
                        cy,
                        r,
                        color,
                        width,
                        ..
                    } => {
                        let p = ease_out_cubic(item_progress(item.created_at, now, idx, 0.40));
                        if p <= 0.001 {
                            continue;
                        }
                        let pts = ellipse_points(ox + *cx, oy + *cy, *r, *r, 56);
                        let (sliced, tip) = slice_polyline(&pts, p);
                        paint_three_pass_polygon(window, &sliced, p >= 1.0, *color, *width, alpha);
                        if let Some(tip_pt) = tip {
                            paint_draw_tip(window, tip_pt, *color, *width);
                        }
                    }
                    DrawVisual::Ellipse {
                        cx,
                        cy,
                        rx,
                        ry,
                        color,
                        width,
                        ..
                    } => {
                        let p = ease_out_cubic(item_progress(item.created_at, now, idx, 0.40));
                        if p <= 0.001 {
                            continue;
                        }
                        let pts = ellipse_points(ox + *cx, oy + *cy, *rx, *ry, 56);
                        let (sliced, tip) = slice_polyline(&pts, p);
                        paint_three_pass_polygon(window, &sliced, p >= 1.0, *color, *width, alpha);
                        if let Some(tip_pt) = tip {
                            paint_draw_tip(window, tip_pt, *color, *width);
                        }
                    }
                    DrawVisual::Line {
                        x1,
                        y1,
                        x2,
                        y2,
                        color,
                        width,
                    } => {
                        let p = ease_out_cubic(item_progress(item.created_at, now, idx, 0.28));
                        if p <= 0.001 {
                            continue;
                        }
                        let pts = [shift(*x1, *y1), shift(*x2, *y2)];
                        let (sliced, tip) = slice_polyline(&pts, p);
                        paint_three_pass_polygon(window, &sliced, false, *color, *width, alpha);
                        if let Some(tip_pt) = tip {
                            paint_draw_tip(window, tip_pt, *color, *width);
                        }
                    }
                    DrawVisual::Arrow {
                        x1,
                        y1,
                        x2,
                        y2,
                        straight,
                        color,
                        width,
                        ..
                    } => {
                        let p = ease_out_cubic(item_progress(item.created_at, now, idx, 0.38));
                        if p <= 0.001 {
                            continue;
                        }
                        let ctrl = arrow_control((*x1, *y1), (*x2, *y2), *straight);
                        let shaft_pts = if let Some((cx, cy)) = ctrl {
                            quadratic_points(shift(*x1, *y1), shift(cx, cy), shift(*x2, *y2), 28)
                        } else {
                            vec![shift(*x1, *y1), shift(*x2, *y2)]
                        };
                        let (sliced, tip) = slice_polyline(&shaft_pts, p);
                        paint_three_pass_polygon(window, &sliced, false, *color, *width, alpha);
                        if let Some(tip_pt) = tip
                            && p < 0.78
                        {
                            paint_draw_tip(window, tip_pt, *color, *width);
                        }

                        // Arrowhead pops in smoothly with exact macOS `headCorners` (`spread = π/7`)
                        let head_t = ((p - 0.70) / 0.30).clamp(0.0, 1.0);
                        if head_t > 0.01 {
                            let head_scale = ease_out_back(head_t).max(0.01);
                            let from_pt = ctrl.unwrap_or((*x1, *y1));
                            let angle = (*y2 - from_pt.1).atan2(*x2 - from_pt.0);
                            let head_size = (11.0 + *width * 1.6) * head_scale;
                            let spread = std::f32::consts::PI / 7.0;
                            let tip_pt = shift(*x2, *y2);
                            let left = shift(
                                *x2 - (angle - spread).cos() * head_size,
                                *y2 - (angle - spread).sin() * head_size,
                            );
                            let right = shift(
                                *x2 - (angle + spread).cos() * head_size,
                                *y2 - (angle + spread).sin() * head_size,
                            );
                            let head_pts = [tip_pt, left, right];
                            let mut halo = round_stroke(2.5);
                            halo.add_polygon(&head_pts, true);
                            if let Ok(path) = halo.build() {
                                window.paint_path(path, hsla(0.0, 0.0, 0.0, 0.28 * head_t * alpha));
                            }
                            let mut head = PathBuilder::fill();
                            head.add_polygon(&head_pts, true);
                            if let Ok(path) = head.build() {
                                window.paint_path(path, color.opacity(head_t * alpha));
                            }
                        }
                    }
                    DrawVisual::Stroke {
                        points,
                        color,
                        width,
                    } => {
                        let p = ease_out_cubic(item_progress(item.created_at, now, idx, 0.45));
                        if p <= 0.001 || points.len() < 2 {
                            continue;
                        }
                        let smooth = catmull_rom_points(points, ox, oy);
                        let (sliced, tip) = slice_polyline(&smooth, p);
                        paint_three_pass_polygon(window, &sliced, false, *color, *width, alpha);
                        if let Some(tip_pt) = tip {
                            paint_draw_tip(window, tip_pt, *color, *width);
                        }
                    }
                    DrawVisual::Marker {
                        points,
                        color,
                        width,
                    } => {
                        let p = ease_out_cubic(item_progress(item.created_at, now, idx, 0.38));
                        if p <= 0.001 || points.len() < 2 {
                            continue;
                        }
                        let smooth = catmull_rom_points(points, ox, oy);
                        let (sliced, _tip) = slice_polyline(&smooth, p);
                        if sliced.len() >= 2 {
                            let mut b = round_stroke(*width);
                            b.move_to(sliced[0]);
                            for &pt in &sliced[1..] {
                                b.line_to(pt);
                            }
                            if let Ok(path) = b.build() {
                                window.paint_path(path, color.opacity(0.38 * alpha));
                            }
                        }
                    }
                    DrawVisual::Card { anchor, color, .. } => {
                        let (cx, cy) = place_card(260.0, 90.0, Some(*anchor), vp, 8.0, 8.0);
                        paint_connector(window, ox, oy, (cx, cy, 260.0, 90.0), *anchor, *color, alpha);
                    }
                    DrawVisual::Answer { anchor, color, .. } => {
                        if let Some(anc) = anchor {
                            let (ax, ay) = place_card(380.0, 220.0, Some(*anc), vp, 16.0, 48.0);
                            paint_connector(window, ox, oy, (ax, ay, 380.0, 220.0), *anc, *color, alpha);
                        }
                    }
                    _ => {}
                }
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full();

    let mut root = div().relative().size_full().child(vector_layer);

    for (idx, item) in items.iter().enumerate() {
        let uid = item.uid;
        let alpha = item.opacity;

        // Render attached labels on Box, Circle, Ellipse, Arrow, Step
        match &item.kind {
            DrawVisual::Box {
                x,
                y,
                w,
                h,
                color,
                label: Some(lbl),
                ..
            } => {
                let p = ease_out_cubic(item_progress(item.created_at, now, idx, 0.42));
                if p > 0.6 {
                    let op = ((p - 0.6) / 0.4).clamp(0.0, 1.0) * alpha;
                    let (lx, ly) = smart_label_pos((*x, *y, *w, *h), lbl, vp);
                    root = root.child(render_shape_label(lbl, lx, ly, *color, op));
                }
            }
            DrawVisual::Circle {
                cx,
                cy,
                r,
                color,
                label: Some(lbl),
                ..
            } => {
                let p = ease_out_cubic(item_progress(item.created_at, now, idx, 0.40));
                if p > 0.6 {
                    let op = ((p - 0.6) / 0.4).clamp(0.0, 1.0) * alpha;
                    let (lx, ly) = smart_label_pos((*cx - *r, *cy - *r, *r * 2.0, *r * 2.0), lbl, vp);
                    root = root.child(render_shape_label(lbl, lx, ly, *color, op));
                }
            }
            DrawVisual::Ellipse {
                cx,
                cy,
                rx,
                ry,
                color,
                label: Some(lbl),
                ..
            } => {
                let p = ease_out_cubic(item_progress(item.created_at, now, idx, 0.40));
                if p > 0.6 {
                    let op = ((p - 0.6) / 0.4).clamp(0.0, 1.0) * alpha;
                    let (lx, ly) =
                        smart_label_pos((*cx - *rx, *cy - *ry, *rx * 2.0, *ry * 2.0), lbl, vp);
                    root = root.child(render_shape_label(lbl, lx, ly, *color, op));
                }
            }
            DrawVisual::Arrow {
                x1,
                y1,
                y2,
                color,
                label: Some(lbl),
                ..
            } => {
                let p = ease_out_cubic(item_progress(item.created_at, now, idx, 0.38));
                if p > 0.6 {
                    let op = ((p - 0.6) / 0.4).clamp(0.0, 1.0) * alpha;
                    let ly = if y1 <= y2 { (*y1 - 32.0).max(8.0) } else { *y1 + 8.0 };
                    root = root.child(render_shape_label(lbl, (*x1 - 40.0).max(8.0), ly, *color, op));
                }
            }
            _ => {}
        }

        match &item.kind {
            DrawVisual::Step {
                number,
                x,
                y,
                color,
                label,
            } => {
                let raw = item_progress(item.created_at, now, idx, 0.24);
                if raw <= 0.001 {
                    continue;
                }
                let p = ease_out_cubic(raw);
                let scale = 0.60 + 0.40 * ease_out_back(raw);
                let sz = 26.0 * scale;
                root = root.child(
                    div()
                        .absolute()
                        .left(px(*x - sz * 0.5))
                        .top(px(*y - sz * 0.5))
                        .w(px(sz))
                        .h(px(sz))
                        .opacity(p * alpha)
                        .rounded_full()
                        .bg(*color)
                        .border_2()
                        .border_color(rgb(0xFFFFFF))
                        .flex()
                        .items_center()
                        .justify_center()
                        .shadow(vec![BoxShadow {
                            color: hsla(0.0, 0.0, 0.0, 0.30 * p * alpha),
                            offset: point(px(0.0), px(2.0)),
                            blur_radius: px(4.0),
                            spread_radius: px(0.0),
                            inset: false,
                        }])
                        .child(
                            div()
                                .text_size(px(13.0 * scale))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(0xFFFFFF))
                                .child(number.to_string()),
                        ),
                );
                if let Some(lbl) = label
                    && raw > 0.5
                {
                    let lx = *x + 19.0;
                    let ly = (*y - 12.0).max(8.0);
                    root = root.child(render_shape_label(lbl, lx, ly, *color, alpha));
                }
            }
            DrawVisual::Label { text, x, y, color } => {
                let p = ease_out_cubic(item_progress(item.created_at, now, idx, 0.26));
                if p <= 0.001 {
                    continue;
                }
                root = root.child(render_shape_label(text, *x, *y + 6.0 * (1.0 - p), *color, p * alpha));
            }
            DrawVisual::Text { text, x, y, color } => {
                let p = ease_out_cubic(item_progress(item.created_at, now, idx, 0.26));
                if p <= 0.001 {
                    continue;
                }
                let dy = 6.0 * (1.0 - p);
                root = root.child(
                    div()
                        .absolute()
                        .left(px(*x))
                        .top(px(*y + dy))
                        .opacity(p * alpha)
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(space::S6))
                        .child(
                            div()
                                .w(px(14.0))
                                .h(px(14.0))
                                .rounded_full()
                                .bg(*color)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    div()
                                        .text_size(px(9.5))
                                        .font_weight(FontWeight::EXTRA_BOLD)
                                        .text_color(rgb(0xFFFFFF))
                                        .child("F"),
                                ),
                        )
                        .child(
                            div()
                                .relative()
                                .child(
                                    div()
                                        .absolute()
                                        .left(px(0.0))
                                        .top(px(1.0))
                                        .text_size(px(15.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(hsla(0.0, 0.0, 0.0, 0.35))
                                        .child(text.clone()),
                                )
                                .child(
                                    div()
                                        .relative()
                                        .text_size(px(15.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(*color)
                                        .child(text.clone()),
                                ),
                        ),
                );
            }
            DrawVisual::Card {
                body,
                anchor,
                color,
            } => {
                let p = ease_out_cubic(item_progress(item.created_at, now, idx, 0.30));
                if p <= 0.001 {
                    continue;
                }
                let (cx, cy) = place_card(260.0, 90.0, Some(*anchor), vp, 8.0, 8.0);
                let dy = 8.0 * (1.0 - p);
                let dismiss_cb = on_dismiss.clone();
                root = root.child(
                    div()
                        .id(("note-card", uid as usize))
                        .cursor_pointer()
                        .absolute()
                        .left(px(cx))
                        .top(px(cy + dy))
                        .opacity(p * alpha)
                        .w(px(260.0))
                        .flex()
                        .flex_row()
                        .rounded(px(radius::CARD))
                        .overflow_hidden()
                        .bg(palette.material_tint)
                        .border_1()
                        .border_color(palette.hairline)
                        .shadow(floating_shadows(p * alpha))
                        .on_click(move |_ev, window, cx| dismiss_cb(uid, window, cx))
                        .child(
                            div()
                                .absolute()
                                .left(px(4.0))
                                .top(px(8.0))
                                .bottom(px(8.0))
                                .w(px(3.0))
                                .rounded(px(2.0))
                                .bg(*color),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .w_full()
                                .px(px(14.0))
                                .py(px(11.0))
                                .flex()
                                .flex_col()
                                .gap(px(space::S4))
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(5.0))
                                        .child(icon(IconKind::ChatBubble, 11.0, *color))
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(palette.ink2)
                                                .child("Freefall"),
                                        ),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .text_size(px(12.5))
                                        .text_color(palette.ink)
                                        .line_height(px(18.0))
                                        .child(body.clone()),
                                ),
                        ),
                );
            }
            DrawVisual::Answer {
                body,
                anchor,
                color,
            } => {
                let p = ease_out_cubic(item_progress(item.created_at, now, idx, 0.32));
                if p <= 0.001 {
                    continue;
                }
                let (ax, ay) = place_card(380.0, 220.0, *anchor, vp, 16.0, 48.0);
                let dy = 10.0 * (1.0 - p);
                let is_copied = copied_answers.contains(&uid);
                let copy_text = body.trim().to_string();
                let on_dismiss_card = on_dismiss.clone();
                let on_dismiss_close = on_dismiss.clone();
                let on_copied_cb = on_copied.clone();

                let blocks = AnswerBlock::parse(body);
                let mut blocks_col = div()
                    .id(("answer-scroll", uid as usize))
                    .w_full()
                    .min_w_0()
                    .max_h(px(360.0))
                    .overflow_y_scroll()
                    .px(px(14.0))
                    .pt(px(4.0))
                    .pb(px(14.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0));

                for block in blocks {
                    blocks_col = blocks_col.child(render_answer_block(&block, *color, palette));
                }

                let card = div()
                    .id(("answer-card", uid as usize))
                    .absolute()
                    .left(px(ax))
                    .top(px(ay + dy))
                    .opacity(p * alpha)
                    .w(px(380.0))
                    .max_h(px(420.0))
                    .rounded(px(radius::BUBBLE))
                    .bg(palette.material_tint)
                    .border_1()
                    .border_color(palette.hairline)
                    .shadow(floating_shadows(p * alpha))
                    .flex()
                    .flex_col()
                    .on_click(move |_ev, window, cx| on_dismiss_card(uid, window, cx))
                    .child(
                        div()
                            .px(px(14.0))
                            .pt(px(10.0))
                            .pb(px(4.0))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(space::S6))
                                    .child(icon(IconKind::ChatBubble, 12.0, *color))
                                    .child(
                                        div()
                                            .text_size(px(typography::CAPTION))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(palette.ink2)
                                            .child("Freefall"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(space::S6))
                                    .child(
                                        div()
                                            .id(("answer-copy", uid as usize))
                                            .cursor_pointer()
                                            .h(px(22.0))
                                            .px(px(8.0))
                                            .rounded_full()
                                            .bg(palette.ink.opacity(0.06))
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(4.0))
                                            .text_size(px(typography::CAPTION))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(palette.ink2)
                                            .on_click(move |_ev, window, cx| {
                                                cx.stop_propagation();
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    copy_text.clone(),
                                                ));
                                                on_copied_cb(uid, window, cx);
                                            })
                                            .child(icon(
                                                if is_copied {
                                                    IconKind::Check
                                                } else {
                                                    IconKind::Copy
                                                },
                                                10.0,
                                                palette.ink2,
                                            ))
                                            .child(if is_copied { "Copied" } else { "Copy" }),
                                    )
                                    .child(
                                        div()
                                            .id(("answer-close", uid as usize))
                                            .cursor_pointer()
                                            .h(px(22.0))
                                            .w(px(22.0))
                                            .rounded_full()
                                            .bg(palette.ink.opacity(0.06))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .on_click(move |_ev, window, cx| {
                                                cx.stop_propagation();
                                                on_dismiss_close(uid, window, cx);
                                            })
                                            .child(icon(IconKind::Xmark, 10.0, palette.ink2)),
                                    ),
                            ),
                    )
                    .child(blocks_col);

                root = root.child(card);
            }
            _ => {}
        }
    }

    root
}

fn render_shape_label(text: &str, x: f32, y: f32, color: Hsla, opacity: f32) -> Div {
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .opacity(opacity)
        .min_h(px(22.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(space::S6))
        .pl(px(4.0))
        .pr(px(10.0))
        .py(px(3.0))
        .rounded_full()
        .bg(color)
        .border_1()
        .border_color(rgba(0xFFFFFFD9))
        .shadow(vec![BoxShadow {
            color: hsla(0.0, 0.0, 0.0, 0.25 * opacity),
            offset: point(px(0.0), px(2.0)),
            blur_radius: px(4.0),
            spread_radius: px(0.0),
            inset: false,
        }])
        .child(
            div()
                .w(px(14.0))
                .h(px(14.0))
                .rounded_full()
                .bg(rgb(0xFFFFFF))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_size(px(9.5))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(color)
                        .child("F"),
                ),
        )
        .child(
            div()
                .text_size(px(12.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(0xFFFFFF))
                .child(text.to_string()),
        )
}

fn render_inline_markdown(text: &str, palette: &Palette) -> Div {
    let mut row = div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_baseline()
        .text_size(px(13.0))
        .text_color(palette.ink)
        .line_height(px(19.0));

    let mut rest = text;
    while !rest.is_empty() {
        let next_bold = rest.find("**");
        let next_code = rest.find('`');
        let next_special = match (next_bold, next_code) {
            (Some(b), Some(c)) => Some(b.min(c)),
            (Some(b), None) => Some(b),
            (None, Some(c)) => Some(c),
            (None, None) => None,
        };

        match next_special {
            None => {
                for tok in rest.split_inclusive(' ') {
                    row = row.child(tok.to_string());
                }
                break;
            }
            Some(pos) if pos > 0 => {
                let plain = &rest[..pos];
                for tok in plain.split_inclusive(' ') {
                    row = row.child(tok.to_string());
                }
                rest = &rest[pos..];
            }
            Some(_) if rest.starts_with("**") => {
                let after = &rest[2..];
                if let Some(end) = after.find("**") {
                    let bold = &after[..end];
                    row = row.child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.ink)
                            .child(bold.to_string()),
                    );
                    rest = &after[end + 2..];
                } else {
                    row = row.child("**".to_string());
                    rest = after;
                }
            }
            Some(_) => {
                let after = &rest[1..];
                if let Some(end) = after.find('`') {
                    let code = &after[..end];
                    row = row.child(
                        div()
                            .px(px(4.0))
                            .rounded(px(4.0))
                            .bg(palette.surface_sunken)
                            .text_size(px(12.0))
                            .text_color(palette.ink)
                            .child(code.to_string()),
                    );
                    rest = &after[end + 1..];
                } else {
                    row = row.child("`".to_string());
                    rest = after;
                }
            }
        }
    }
    row
}

fn render_answer_block(block: &AnswerBlock, accent: Hsla, palette: &Palette) -> Div {
    match block {
        AnswerBlock::Heading { level, text } => div()
            .pt(px(2.0))
            .text_size(px(if *level == 1 { 15.0 } else { 13.5 }))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(palette.ink)
            .child(text.clone()),
        AnswerBlock::Paragraph(text) => render_inline_markdown(text, palette),
        AnswerBlock::Bullet(text) => div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_row()
            .items_start()
            .gap(px(7.0))
            .child(
                div()
                    .mt(px(7.0))
                    .w(px(5.0))
                    .h(px(5.0))
                    .rounded_full()
                    .flex_shrink_0()
                    .bg(accent),
            )
            .child(div().flex_1().min_w_0().child(render_inline_markdown(text, palette))),
        AnswerBlock::Numbered { n, text } => div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_row()
            .items_start()
            .gap(px(7.0))
            .child(
                div()
                    .w(px(18.0))
                    .h(px(18.0))
                    .rounded_full()
                    .flex_shrink_0()
                    .bg(accent)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(0xFFFFFF))
                    .child(n.to_string()),
            )
            .child(div().flex_1().min_w_0().child(render_inline_markdown(text, palette))),
        AnswerBlock::Code(text) => div()
            .w_full()
            .min_w_0()
            .p(px(8.0))
            .rounded(px(6.0))
            .bg(palette.surface_sunken)
            .text_size(px(typography::MONO))
            .text_color(palette.ink)
            .child(text.clone()),
        AnswerBlock::Rule => div().w_full().h(px(1.0)).bg(palette.hairline),
    }
}
