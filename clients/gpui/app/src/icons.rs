//! Crisp vector icons rendered via GPUI `canvas` matching macOS SF Symbols
//! used across PopoverView, SettingsView, HistoryView, OnboardingView, and DrawLayer.

use gpui::{
    Hsla, IntoElement, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, Point, StrokeOptions,
    Styled, canvas, point, px,
};

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum IconKind {
    Mic,
    Gear,
    Cpu,
    Shield,
    Command,
    Lock,
    Info,
    Check,
    CheckCircle,
    CircleEmpty,
    CircleDashed,
    Xmark,
    Warning,
    Copy,
    Search,
    Play,
    ChevronLeft,
    ChevronRight,
    ChevronDown,
    Keyboard,
    Waveform,
    Cloud,
    Speaker,
    HandTap,
    HandRaised,
    ScreenRecord,
    ChatBubble,
    Desktop,
    Building,
    Spark,
}

fn round_stroke(width: f32) -> PathBuilder {
    PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
        line_width: width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    }))
}

fn circle_pts(cx: f32, cy: f32, r: f32, segs: usize) -> Vec<Point<Pixels>> {
    (0..=segs)
        .map(|i| {
            let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
            point(px(cx + r * a.cos()), px(cy + r * a.sin()))
        })
        .collect()
}

/// Render a vector icon at `size_px` in `color`.
pub fn icon(kind: IconKind, size_px: f32, color: Hsla) -> impl IntoElement {
    canvas(
        move |_bounds, _window, _cx| (),
        move |bounds, _, window, _cx| {
            let ox = f32::from(bounds.origin.x);
            let oy = f32::from(bounds.origin.y);
            let s = f32::from(bounds.size.width).min(f32::from(bounds.size.height));
            let k = s / 16.0;
            let pt = |x: f32, y: f32| point(px(ox + x * k), px(oy + y * k));

            match kind {
                IconKind::Mic => {
                    // Capsule body
                    let mut body = PathBuilder::fill();
                    let pts = [
                        pt(6.0, 3.0),
                        pt(10.0, 3.0),
                        pt(10.0, 8.2),
                        pt(9.3, 9.6),
                        pt(8.0, 10.2),
                        pt(6.7, 9.6),
                        pt(6.0, 8.2),
                    ];
                    body.add_polygon(&pts, true);
                    if let Ok(p) = body.build() {
                        window.paint_path(p, color);
                    }
                    // Rounded top cap
                    let mut top = PathBuilder::fill();
                    top.add_polygon(&circle_pts(ox + 8.0 * k, oy + 3.2 * k, 2.0 * k, 12), true);
                    if let Ok(p) = top.build() {
                        window.paint_path(p, color);
                    }
                    // U-cradle
                    let mut arc = round_stroke(1.4 * k);
                    for i in 0..=12 {
                        let a = std::f32::consts::PI * (i as f32 / 12.0);
                        let p = pt(8.0 + 4.0 * a.cos(), 8.0 + 3.8 * a.sin());
                        if i == 0 {
                            arc.move_to(p);
                        } else {
                            arc.line_to(p);
                        }
                    }
                    if let Ok(p) = arc.build() {
                        window.paint_path(p, color);
                    }
                    // Stem + base
                    let mut stem = round_stroke(1.4 * k);
                    stem.move_to(pt(8.0, 11.8));
                    stem.line_to(pt(8.0, 14.2));
                    stem.move_to(pt(5.5, 14.2));
                    stem.line_to(pt(10.5, 14.2));
                    if let Ok(p) = stem.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::Gear => {
                    let mut ring = round_stroke(1.5 * k);
                    ring.add_polygon(&circle_pts(ox + 8.0 * k, oy + 8.0 * k, 3.8 * k, 20), true);
                    if let Ok(p) = ring.build() {
                        window.paint_path(p, color);
                    }
                    let mut teeth = round_stroke(1.7 * k);
                    for i in 0..8 {
                        let a = (i as f32 / 8.0) * std::f32::consts::TAU;
                        teeth.move_to(pt(8.0 + 4.7 * a.cos(), 8.0 + 4.7 * a.sin()));
                        teeth.line_to(pt(8.0 + 6.4 * a.cos(), 8.0 + 6.4 * a.sin()));
                    }
                    if let Ok(p) = teeth.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::Cpu => {
                    let mut box_p = round_stroke(1.4 * k);
                    box_p.add_polygon(
                        &[pt(4.2, 4.2), pt(11.8, 4.2), pt(11.8, 11.8), pt(4.2, 11.8)],
                        true,
                    );
                    if let Ok(p) = box_p.build() {
                        window.paint_path(p, color);
                    }
                    let mut core = PathBuilder::fill();
                    core.add_polygon(
                        &[pt(6.2, 6.2), pt(9.8, 6.2), pt(9.8, 9.8), pt(6.2, 9.8)],
                        true,
                    );
                    if let Ok(p) = core.build() {
                        window.paint_path(p, color);
                    }
                    let mut pins = round_stroke(1.2 * k);
                    for pos in [6.0_f32, 10.0_f32] {
                        pins.move_to(pt(pos, 1.8));
                        pins.line_to(pt(pos, 3.8));
                        pins.move_to(pt(pos, 12.2));
                        pins.line_to(pt(pos, 14.2));
                        pins.move_to(pt(1.8, pos));
                        pins.line_to(pt(3.8, pos));
                        pins.move_to(pt(12.2, pos));
                        pins.line_to(pt(14.2, pos));
                    }
                    if let Ok(p) = pins.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::Shield => {
                    let mut sh = PathBuilder::fill();
                    sh.add_polygon(
                        &[
                            pt(8.0, 2.0),
                            pt(13.2, 4.0),
                            pt(12.8, 9.0),
                            pt(8.0, 14.0),
                            pt(3.2, 9.0),
                            pt(2.8, 4.0),
                        ],
                        true,
                    );
                    if let Ok(p) = sh.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::Command => {
                    let mut c = round_stroke(1.35 * k);
                    c.add_polygon(
                        &[pt(5.8, 5.8), pt(10.2, 5.8), pt(10.2, 10.2), pt(5.8, 10.2)],
                        true,
                    );
                    for (cx, cy) in [(4.2, 4.2), (11.8, 4.2), (4.2, 11.8), (11.8, 11.8)] {
                        c.add_polygon(&circle_pts(ox + cx * k, oy + cy * k, 1.7 * k, 12), true);
                    }
                    if let Ok(p) = c.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::Lock => {
                    let mut shackle = round_stroke(1.5 * k);
                    shackle.move_to(pt(5.2, 7.2));
                    shackle.line_to(pt(5.2, 4.8));
                    for i in 0..=10 {
                        let a = std::f32::consts::PI + std::f32::consts::PI * (i as f32 / 10.0);
                        shackle.line_to(pt(8.0 + 2.8 * a.cos(), 4.8 + 2.6 * a.sin()));
                    }
                    shackle.line_to(pt(10.8, 7.2));
                    if let Ok(p) = shackle.build() {
                        window.paint_path(p, color);
                    }
                    let mut body = PathBuilder::fill();
                    body.add_polygon(
                        &[pt(3.4, 7.2), pt(12.6, 7.2), pt(12.6, 13.8), pt(3.4, 13.8)],
                        true,
                    );
                    if let Ok(p) = body.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::Info => {
                    let mut dot = PathBuilder::fill();
                    dot.add_polygon(&circle_pts(ox + 8.0 * k, oy + 4.3 * k, 1.15 * k, 10), true);
                    if let Ok(p) = dot.build() {
                        window.paint_path(p, color);
                    }
                    let mut stem = round_stroke(1.8 * k);
                    stem.move_to(pt(8.0, 7.2));
                    stem.line_to(pt(8.0, 12.6));
                    if let Ok(p) = stem.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::Check => {
                    let mut b = round_stroke(2.1 * k);
                    b.move_to(pt(3.2, 8.4));
                    b.line_to(pt(6.6, 11.8));
                    b.line_to(pt(13.0, 4.6));
                    if let Ok(p) = b.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::CheckCircle => {
                    let mut fill = PathBuilder::fill();
                    fill.add_polygon(&circle_pts(ox + 8.0 * k, oy + 8.0 * k, 6.8 * k, 20), true);
                    if let Ok(p) = fill.build() {
                        window.paint_path(p, color);
                    }
                    let mut chk = round_stroke(1.8 * k);
                    chk.move_to(pt(4.8, 8.3));
                    chk.line_to(pt(7.1, 10.6));
                    chk.line_to(pt(11.5, 5.6));
                    if let Ok(p) = chk.build() {
                        window.paint_path(p, gpui::white());
                    }
                }
                IconKind::CircleEmpty => {
                    let mut ring = round_stroke(1.4 * k);
                    ring.add_polygon(&circle_pts(ox + 8.0 * k, oy + 8.0 * k, 6.0 * k, 20), true);
                    if let Ok(p) = ring.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::CircleDashed => {
                    let segs = 8;
                    for i in 0..segs {
                        let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
                        let a1 = a0 + 0.42;
                        let mut arc = round_stroke(1.5 * k);
                        arc.move_to(pt(8.0 + 5.8 * a0.cos(), 8.0 + 5.8 * a0.sin()));
                        arc.line_to(pt(8.0 + 5.8 * a1.cos(), 8.0 + 5.8 * a1.sin()));
                        if let Ok(p) = arc.build() {
                            window.paint_path(p, color);
                        }
                    }
                }
                IconKind::Xmark => {
                    let mut x = round_stroke(1.9 * k);
                    x.move_to(pt(4.0, 4.0));
                    x.line_to(pt(12.0, 12.0));
                    x.move_to(pt(12.0, 4.0));
                    x.line_to(pt(4.0, 12.0));
                    if let Ok(p) = x.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::Warning => {
                    let mut tri = PathBuilder::fill();
                    tri.add_polygon(&[pt(8.0, 2.2), pt(14.2, 13.4), pt(1.8, 13.4)], true);
                    if let Ok(p) = tri.build() {
                        window.paint_path(p, color);
                    }
                    let mut bang = round_stroke(1.4 * k);
                    bang.move_to(pt(8.0, 6.0));
                    bang.line_to(pt(8.0, 9.6));
                    if let Ok(p) = bang.build() {
                        window.paint_path(p, gpui::white());
                    }
                    let mut dot = PathBuilder::fill();
                    dot.add_polygon(&circle_pts(ox + 8.0 * k, oy + 11.5 * k, 0.85 * k, 8), true);
                    if let Ok(p) = dot.build() {
                        window.paint_path(p, gpui::white());
                    }
                }
                IconKind::Copy => {
                    let mut back = round_stroke(1.3 * k);
                    back.add_polygon(
                        &[pt(5.5, 2.5), pt(13.0, 2.5), pt(13.0, 10.5), pt(5.5, 10.5)],
                        true,
                    );
                    if let Ok(p) = back.build() {
                        window.paint_path(p, color);
                    }
                    let mut front = round_stroke(1.3 * k);
                    front.move_to(pt(5.0, 5.5));
                    front.line_to(pt(3.0, 5.5));
                    front.line_to(pt(3.0, 13.5));
                    front.line_to(pt(10.5, 13.5));
                    front.line_to(pt(10.5, 11.0));
                    if let Ok(p) = front.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::Search => {
                    let mut ring = round_stroke(1.6 * k);
                    ring.add_polygon(&circle_pts(ox + 7.0 * k, oy + 7.0 * k, 4.4 * k, 18), true);
                    if let Ok(p) = ring.build() {
                        window.paint_path(p, color);
                    }
                    let mut h = round_stroke(1.8 * k);
                    h.move_to(pt(10.3, 10.3));
                    h.line_to(pt(13.8, 13.8));
                    if let Ok(p) = h.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::Play => {
                    let mut tri = PathBuilder::fill();
                    tri.add_polygon(&[pt(4.5, 2.8), pt(13.2, 8.0), pt(4.5, 13.2)], true);
                    if let Ok(p) = tri.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::ChevronLeft => {
                    let mut b = round_stroke(1.8 * k);
                    b.move_to(pt(10.2, 3.6));
                    b.line_to(pt(5.6, 8.0));
                    b.line_to(pt(10.2, 12.4));
                    if let Ok(p) = b.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::ChevronRight => {
                    let mut b = round_stroke(1.8 * k);
                    b.move_to(pt(5.8, 3.6));
                    b.line_to(pt(10.4, 8.0));
                    b.line_to(pt(5.8, 12.4));
                    if let Ok(p) = b.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::ChevronDown => {
                    let mut b = round_stroke(1.8 * k);
                    b.move_to(pt(3.6, 5.8));
                    b.line_to(pt(8.0, 10.4));
                    b.line_to(pt(12.4, 5.8));
                    if let Ok(p) = b.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::Keyboard => {
                    let mut kb = round_stroke(1.3 * k);
                    kb.add_polygon(
                        &[pt(1.8, 4.2), pt(14.2, 4.2), pt(14.2, 12.2), pt(1.8, 12.2)],
                        true,
                    );
                    kb.move_to(pt(4.5, 10.0));
                    kb.line_to(pt(11.5, 10.0));
                    for x in [4.2, 6.7, 9.3, 11.8] {
                        kb.move_to(pt(x, 6.8));
                        kb.line_to(pt(x + 0.5, 6.8));
                    }
                    if let Ok(p) = kb.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::Waveform => {
                    let mut wf = round_stroke(1.6 * k);
                    let bars = [(2.6, 6.0, 10.0), (5.3, 3.5, 12.5), (8.0, 2.0, 14.0), (10.7, 4.5, 11.5), (13.4, 6.5, 9.5)];
                    for (x, y0, y1) in bars {
                        wf.move_to(pt(x, y0));
                        wf.line_to(pt(x, y1));
                    }
                    if let Ok(p) = wf.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::Cloud => {
                    let mut c = round_stroke(1.5 * k);
                    c.move_to(pt(4.5, 12.2));
                    c.line_to(pt(12.2, 12.2));
                    c.line_to(pt(13.6, 10.6));
                    c.line_to(pt(13.2, 8.4));
                    c.line_to(pt(11.2, 7.6));
                    c.line_to(pt(10.0, 5.0));
                    c.line_to(pt(6.8, 4.8));
                    c.line_to(pt(5.2, 7.4));
                    c.line_to(pt(3.0, 8.4));
                    c.line_to(pt(2.6, 10.6));
                    c.close();
                    if let Ok(p) = c.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::Speaker => {
                    let mut sp = PathBuilder::fill();
                    sp.add_polygon(
                        &[pt(2.4, 6.0), pt(5.4, 6.0), pt(8.8, 3.2), pt(8.8, 12.8), pt(5.4, 10.0), pt(2.4, 10.0)],
                        true,
                    );
                    if let Ok(p) = sp.build() {
                        window.paint_path(p, color);
                    }
                    let mut w = round_stroke(1.4 * k);
                    w.move_to(pt(11.2, 5.6));
                    w.line_to(pt(12.2, 8.0));
                    w.line_to(pt(11.2, 10.4));
                    w.move_to(pt(13.2, 4.2));
                    w.line_to(pt(14.5, 8.0));
                    w.line_to(pt(13.2, 11.8));
                    if let Ok(p) = w.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::HandTap | IconKind::HandRaised => {
                    let mut h = round_stroke(1.5 * k);
                    h.move_to(pt(8.0, 2.4));
                    h.line_to(pt(8.0, 8.8));
                    h.move_to(pt(5.5, 4.8));
                    h.line_to(pt(5.5, 9.2));
                    h.move_to(pt(10.5, 4.5));
                    h.line_to(pt(10.5, 9.2));
                    h.move_to(pt(12.8, 6.5));
                    h.line_to(pt(12.8, 10.2));
                    h.line_to(pt(11.0, 13.4));
                    h.line_to(pt(5.2, 13.4));
                    h.line_to(pt(3.4, 9.6));
                    h.line_to(pt(5.0, 8.4));
                    if let Ok(p) = h.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::ScreenRecord => {
                    let mut frame = round_stroke(1.4 * k);
                    frame.add_polygon(
                        &[pt(2.0, 3.2), pt(14.0, 3.2), pt(14.0, 12.8), pt(2.0, 12.8)],
                        true,
                    );
                    if let Ok(p) = frame.build() {
                        window.paint_path(p, color);
                    }
                    let mut rec = PathBuilder::fill();
                    rec.add_polygon(&circle_pts(ox + 8.0 * k, oy + 8.0 * k, 2.3 * k, 12), true);
                    if let Ok(p) = rec.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::ChatBubble => {
                    let mut b = PathBuilder::fill();
                    b.add_polygon(
                        &[
                            pt(2.5, 3.2),
                            pt(13.5, 3.2),
                            pt(13.5, 11.0),
                            pt(7.2, 11.0),
                            pt(4.0, 13.8),
                            pt(4.6, 11.0),
                            pt(2.5, 11.0),
                        ],
                        true,
                    );
                    if let Ok(p) = b.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::Desktop => {
                    let mut d = round_stroke(1.4 * k);
                    d.add_polygon(
                        &[pt(2.0, 2.8), pt(14.0, 2.8), pt(14.0, 10.8), pt(2.0, 10.8)],
                        true,
                    );
                    d.move_to(pt(8.0, 10.8));
                    d.line_to(pt(8.0, 13.4));
                    d.move_to(pt(5.0, 13.4));
                    d.line_to(pt(11.0, 13.4));
                    if let Ok(p) = d.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::Building => {
                    let mut b = round_stroke(1.4 * k);
                    b.add_polygon(
                        &[pt(3.5, 2.2), pt(12.5, 2.2), pt(12.5, 13.8), pt(3.5, 13.8)],
                        true,
                    );
                    for y in [5.0, 8.0, 11.0] {
                        b.move_to(pt(6.0, y));
                        b.line_to(pt(6.8, y));
                        b.move_to(pt(9.2, y));
                        b.line_to(pt(10.0, y));
                    }
                    if let Ok(p) = b.build() {
                        window.paint_path(p, color);
                    }
                }
                IconKind::Spark => {
                    let mut sp = PathBuilder::fill();
                    sp.add_polygon(
                        &[
                            pt(8.0, 1.8),
                            pt(9.8, 6.2),
                            pt(14.2, 8.0),
                            pt(9.8, 9.8),
                            pt(8.0, 14.2),
                            pt(6.2, 9.8),
                            pt(1.8, 8.0),
                            pt(6.2, 6.2),
                        ],
                        true,
                    );
                    if let Ok(p) = sp.build() {
                        window.paint_path(p, color);
                    }
                }
            }
        },
    )
    .w(px(size_px))
    .h(px(size_px))
    .flex_shrink_0()
}
