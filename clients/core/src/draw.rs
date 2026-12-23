//! Drawing on screen (`x-draw` in protocol/freefall-protocol.v1.json, the
//! brain's `draw.py`): the canonical draw lines the brain sends to a client
//! with the `draw` capability, where each drawing goes in global points, the
//! layout an overlay paints, the limits and the password-field check.
//!
//! OS-neutral and tested on any OS. A client draws through the
//! [`crate::backend::Draw`] seam; the session places and checks every line
//! here first. Drawings never post input.
//!
//! ```text
//! box X Y W H ["label"] | box #N          (highlight is the same shape)
//! circle X Y R ["label"] | circle #N      ellipse X Y W H | ellipse #N
//! line X1 Y1 X2 Y2                        arrow X1 Y1 X2 Y2 ["label"] | arrow #N
//! stroke X1 Y1 X2 Y2 ...                  step K X Y ["label"] | step K #N
//! label X Y "text" | label #N "text"      card X Y "text" | card #N "text"
//! text X Y "text"                         pen X Y DX DY ... | marker X Y DX DY ...
//! erase @id | erase X Y W H               clear
//! answer "markdown" | answer #N "..." | answer X Y "..."
//! point X Y ["label"] | point #N ["label"]   (Guide: the pointer reticle)
//! ```
//!
//! Options: `@id`, `color=NAME|#RRGGBB[AA]` (or a bare name), `keep`,
//! `width=N`, `straight`; `icon=` and `speed=` are accepted and not shown
//! (no SF Symbols, no paced ink on this client).

use crate::plan::Mapping;

/// Drawings on screen at once (the oldest one not kept goes first) and kept ones.
pub const MAX_ON_SCREEN: usize = 24;
pub const MAX_KEPT: usize = 8;
/// Seconds a drawing stays before it goes (unless kept).
pub const LIFE_S: f64 = 6.0;
pub const MAX_LABEL: usize = 120;
pub const MAX_TEXT: usize = 120;
pub const MAX_CARD: usize = 600;
pub const MAX_ANSWER: usize = 4000;
pub const MAX_STROKE_POINTS: usize = 48;
pub const MAX_INK_MOVES: usize = 64;
pub const MAX_STEP: i64 = 99;
pub const MAX_WIDTH: i64 = 24;
/// Lowest alpha of a `#RRGGBBAA` colour (the brain's `MIN_ALPHA`).
pub const MIN_ALPHA: u8 = 0x40;

/// The error of a drawing that would cover a password field.
pub const SECURE_FIELD: &str = "draw_secure_field: never drawn over a password field";

/// `[r, g, b, a]`, straight (not premultiplied) alpha.
pub type Rgba = [u8; 4];

/// The theme: dark and minimal, one accent per state.
pub mod theme {
    use super::Rgba;
    /// Idle and pointing (Guide, dry-run).
    pub const BLUE: Rgba = [0x3B, 0x82, 0xF6, 0xFF];
    /// Acting (Background, Drive).
    pub const CYAN: Rgba = [0x38, 0xBD, 0xF8, 0xFF];
    /// Awaiting confirmation.
    pub const AMBER: Rgba = [0xF5, 0x9E, 0x0B, 0xFF];
    /// Stop and error.
    pub const RED: Rgba = [0xEF, 0x44, 0x44, 0xFF];
    /// Semi-opaque backdrop of text cards and labels.
    pub const BACKDROP: Rgba = [0x0B, 0x0D, 0x12, 0xE6];
    /// Text on the backdrop.
    pub const TEXT: Rgba = [0xF3, 0xF4, 0xF6, 0xFF];
}

/// The colour names the brain accepts, in this theme.
pub fn named_color(name: &str) -> Option<Rgba> {
    let rgb: [u8; 3] = match name {
        "red" => [0xEF, 0x44, 0x44],
        "orange" => [0xF9, 0x73, 0x16],
        "yellow" => [0xF5, 0x9E, 0x0B],
        "green" => [0x22, 0xC5, 0x5E],
        "mint" => [0x34, 0xD3, 0x99],
        "teal" => [0x14, 0xB8, 0xA6],
        "cyan" => [0x38, 0xBD, 0xF8],
        "blue" => [0x3B, 0x82, 0xF6],
        "indigo" => [0x63, 0x66, 0xF1],
        "purple" => [0xA8, 0x55, 0xF7],
        "pink" => [0xEC, 0x48, 0x99],
        "brown" => [0xA1, 0x62, 0x07],
        "gray" | "grey" => [0x9C, 0xA3, 0xAF],
        "white" => [0xF8, 0xFA, 0xFC],
        "black" => [0x0B, 0x0D, 0x12],
        _ => return None,
    };
    Some([rgb[0], rgb[1], rgb[2], 0xFF])
}

fn hex_color(s: &str) -> Result<Option<Rgba>, String> {
    let Some(h) = s.strip_prefix('#') else {
        return Ok(None);
    };
    if !(h.len() == 6 || h.len() == 8) || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Ok(None);
    }
    let byte = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0);
    let a = if h.len() == 8 { byte(6) } else { 0xFF };
    if a < MIN_ALPHA {
        return Err(format!("color {s} is nearly invisible"));
    }
    Ok(Some([byte(0), byte(2), byte(4), a]))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Box,
    Circle,
    Ellipse,
    Line,
    Arrow,
    Stroke,
    Step,
    Label,
    Card,
    Text,
    Pen,
    Marker,
    Erase,
    Answer,
    /// `point X Y` / `point #N`: the pointer reticle.
    Point,
    Clear,
}

impl Shape {
    fn of(verb: &str) -> Option<Shape> {
        Some(match verb {
            "box" | "highlight" | "rect" | "rectangle" => Shape::Box,
            "circle" => Shape::Circle,
            "ellipse" | "oval" => Shape::Ellipse,
            "line" => Shape::Line,
            "arrow" => Shape::Arrow,
            "stroke" | "polyline" => Shape::Stroke,
            "step" | "badge" => Shape::Step,
            "label" => Shape::Label,
            "card" | "callout" => Shape::Card,
            "text" => Shape::Text,
            "pen" => Shape::Pen,
            "marker" | "highlighter" => Shape::Marker,
            "erase" | "eraser" => Shape::Erase,
            "answer" => Shape::Answer,
            "point" => Shape::Point,
            "clear" => Shape::Clear,
            _ => return None,
        })
    }
    fn takes_element(self) -> bool {
        matches!(
            self,
            Shape::Box
                | Shape::Circle
                | Shape::Ellipse
                | Shape::Arrow
                | Shape::Step
                | Shape::Label
                | Shape::Card
                | Shape::Answer
                | Shape::Point
        )
    }
    fn needs_text(self) -> bool {
        matches!(self, Shape::Label | Shape::Card | Shape::Text | Shape::Answer)
    }
    fn takes_label(self) -> bool {
        matches!(
            self,
            Shape::Box | Shape::Circle | Shape::Ellipse | Shape::Arrow | Shape::Step | Shape::Point
        )
    }
    fn text_limit(self) -> usize {
        match self {
            Shape::Card => MAX_CARD,
            Shape::Answer => MAX_ANSWER,
            Shape::Text => MAX_TEXT,
            _ => MAX_LABEL,
        }
    }
}

/// One parsed draw line, coordinates still in frame pixels.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Spec {
    pub shape: Option<Shape>,
    pub nums: Vec<i64>,
    /// `#N`: an element of the named table.
    pub element: Option<u32>,
    pub step: Option<u32>,
    /// The label, or the text of label, card, text and answer.
    pub text: Option<String>,
    pub id: Option<String>,
    pub color: Option<Rgba>,
    pub keep: bool,
    pub width: Option<u32>,
    pub straight: bool,
}

impl Spec {
    pub fn shape(&self) -> Shape {
        self.shape.unwrap_or(Shape::Clear)
    }
}

/// Whether a line is a draw line this module handles. `point "instruction"`
/// (the pointer lane) is not: it has no place to show.
pub fn is_draw_line(line: &str) -> bool {
    let line = line.trim();
    let (verb, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    match Shape::of(&verb.to_ascii_lowercase()) {
        Some(Shape::Point) => {
            let first = rest.trim_start();
            first.starts_with('#') || first.starts_with(|c: char| c.is_ascii_digit() || c == '-')
        }
        Some(_) => true,
        None => false,
    }
}

/// Split on spaces and commas outside quotes; quoted tokens keep their quotes.
fn tokens(rest: &str) -> Result<Vec<String>, String> {
    let s: Vec<char> = rest.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    loop {
        while i < s.len() && (s[i].is_whitespace() || s[i] == ',') {
            i += 1;
        }
        if i >= s.len() {
            return Ok(out);
        }
        if s[i] == '"' || s[i] == '\'' {
            let q = s[i];
            let mut j = i + 1;
            while j < s.len() && s[j] != q {
                j += if s[j] == '\\' { 2 } else { 1 };
            }
            if j >= s.len() {
                return Err("unterminated quoted string".into());
            }
            out.push(s[i..=j].iter().collect());
            i = j + 1;
        } else {
            let mut j = i;
            while j < s.len() && !(s[j].is_whitespace() || matches!(s[j], ',' | '"' | '\'')) {
                j += 1;
            }
            out.push(s[i..j].iter().collect());
            i = j;
        }
    }
}

fn quoted(t: &str) -> bool {
    t.len() >= 2 && (t.starts_with('"') || t.starts_with('\'')) && t.chars().last() == t.chars().next()
}

fn unquote(t: &str) -> String {
    let inner: Vec<char> = t.chars().collect();
    let mut out = String::new();
    let mut chars = inner[1..inner.len() - 1].iter();
    while let Some(&c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some(&c @ ('"' | '\'' | '\\')) => out.push(c),
            Some(&c) => out.extend(['\\', c]),
            None => out.push('\\'),
        }
    }
    out
}

/// A whole or decimal number in the i32 range, rounded half to even.
fn number(t: &str) -> Option<i64> {
    let unsigned = t.strip_prefix('-').unwrap_or(t);
    let (whole, part) = unsigned.split_once('.').unwrap_or((unsigned, "0"));
    if [whole, part]
        .iter()
        .any(|s| s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let v = t.parse::<f64>().ok()?;
    (i32::MIN as f64..=i32::MAX as f64)
        .contains(&v)
        .then(|| v.round_ties_even() as i64)
}

fn element_ref(t: &str) -> Option<u32> {
    let d = t.strip_prefix('#')?;
    (!d.is_empty() && d.len() <= 6 && d.bytes().all(|b| b.is_ascii_digit()))
        .then(|| d.parse().ok())
        .flatten()
        .filter(|n| *n >= 1)
}

fn text(raw: &str, shape: Shape) -> Result<String, String> {
    let t = unquote(raw);
    let multi = matches!(shape, Shape::Card | Shape::Answer);
    let s = if multi {
        t.trim().to_string()
    } else {
        t.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let limit = shape.text_limit();
    if s.chars().count() > limit {
        return Err(format!("text longer than {limit} chars"));
    }
    if s.chars()
        .any(|c| c.is_control() && !(multi && (c == '\n' || c == '\t')))
    {
        return Err("text has control characters".into());
    }
    Ok(s)
}

fn options(spec: &mut Spec, opts: &[String]) -> Result<(), String> {
    for o in opts {
        let (key, value) = match o.split_once('=') {
            Some((k, v)) => (k.to_ascii_lowercase(), Some(v)),
            None => (o.to_ascii_lowercase(), None),
        };
        let valid_id = |s: &str| {
            (1..=24).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        };
        if let Some(name) = o.strip_prefix('@').or(if key == "id" { value } else { None }) {
            if !valid_id(name) {
                return Err(format!("bad id {o}"));
            }
            spec.id = Some(name.to_string());
        } else if key == "keep" && value.is_none() {
            spec.keep = true;
        } else if key == "straight" && value.is_none() {
            spec.straight = true;
        } else if matches!(key.as_str(), "color" | "colour") || (value.is_none() && named_color(&key).is_some()) {
            let c = value.unwrap_or(&key);
            spec.color = match named_color(&c.to_ascii_lowercase()) {
                Some(c) => Some(c),
                None => Some(hex_color(c)?.ok_or_else(|| format!("unknown color {c}"))?),
            };
        } else if key == "width" {
            match value.and_then(number) {
                Some(w) if (1..=MAX_WIDTH).contains(&w) => spec.width = Some(w as u32),
                _ => return Err(format!("width must be 1-{MAX_WIDTH}")),
            }
        } else if matches!(key.as_str(), "icon" | "speed") && value.is_some() {
            // Accepted, not shown here: SF Symbols and paced ink are the Mac's.
        } else {
            return Err(format!("unknown option {o}"));
        }
    }
    Ok(())
}

/// Parse one canonical draw line (as `draw.format_line` writes it).
pub fn parse(line: &str) -> Result<Spec, String> {
    let line = line.trim();
    let (verb, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    let shape = Shape::of(&verb.to_ascii_lowercase()).ok_or_else(|| format!("unknown draw verb {verb}"))?;
    let mut spec = Spec {
        shape: Some(shape),
        ..Default::default()
    };
    if shape == Shape::Clear {
        return Ok(spec);
    }
    let toks = tokens(rest)?;
    let mut i = 0;
    if shape == Shape::Step {
        match toks.first().and_then(|t| number(t)) {
            Some(k) if (1..=MAX_STEP).contains(&k) => spec.step = Some(k as u32),
            _ => return Err(format!("step needs K 1-{MAX_STEP}")),
        }
        i = 1;
    }
    if let Some(n) = toks.get(i).and_then(|t| element_ref(t)) {
        if !shape.takes_element() {
            return Err("this shape takes coordinates, not #N".into());
        }
        spec.element = Some(n);
        i += 1;
    } else {
        while let Some(v) = toks.get(i).and_then(|t| number(t)) {
            spec.nums.push(v);
            i += 1;
        }
    }
    if let Some(t) = toks.get(i).filter(|t| quoted(t)) {
        if !(shape.takes_label() || shape.needs_text()) {
            return Err("this shape takes no text".into());
        }
        let t = text(t, shape)?;
        spec.text = (!t.is_empty()).then_some(t);
        i += 1;
    }
    options(&mut spec, &toks[i..])?;
    if shape.needs_text() && spec.text.is_none() {
        return Err("needs text".into());
    }
    if spec.element.is_none() {
        geometry(&spec)?;
    }
    Ok(spec)
}

fn geometry(spec: &Spec) -> Result<(), String> {
    let n = spec.nums.len();
    let ok = match spec.shape() {
        Shape::Box | Shape::Ellipse => n == 4 && spec.nums[2] > 0 && spec.nums[3] > 0,
        Shape::Circle => n == 3 && spec.nums[2] > 0,
        Shape::Line | Shape::Arrow => n == 4 && spec.nums[..2] != spec.nums[2..],
        Shape::Stroke => n % 2 == 0 && (4..=2 * MAX_STROKE_POINTS).contains(&n),
        Shape::Pen | Shape::Marker => n % 2 == 0 && (4..=2 + 2 * MAX_INK_MOVES).contains(&n),
        Shape::Step | Shape::Label | Shape::Card | Shape::Text | Shape::Point => n == 2,
        Shape::Answer => n == 0 || n == 2,
        Shape::Erase => (n == 0 && spec.id.is_some()) || (n == 4 && spec.id.is_none()),
        Shape::Clear => true,
    };
    if ok { Ok(()) } else { Err("bad geometry".into()) }
}

/// A drawing placed on screen, global points (physical pixels on Windows).
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing {
    pub shape: Shape,
    pub id: Option<String>,
    pub color: Rgba,
    /// Stroke width in points before the display scale.
    pub width: f64,
    pub keep: bool,
    pub text: Option<String>,
    pub step: Option<u32>,
    pub straight: bool,
    /// Box and ellipse: `[x, y, w, h]`; circle: its square; an element: its
    /// frame; anything at a point: a zero-size rect there; a free answer: none.
    pub rect: Option<[f64; 4]>,
    /// Line and arrow: tail then head; stroke, pen and marker: the path.
    pub points: Vec<(f64, f64)>,
    /// Placed on an element (`#N`): draw around it.
    pub on_element: bool,
    /// Session clock when it was drawn.
    pub born: f64,
}

/// What the overlay shows: the drawings, the display they are on, and its scale.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub drawings: Vec<Drawing>,
    /// The session's display, `[x, y, w, h]` in global points.
    pub bounds: [f64; 4],
    /// Text and stroke scale of that display (1.0 at 96 DPI).
    pub scale: f64,
}

/// Place a parsed line. `map`: the frame the line's pixels are in;
/// `element`: the `#N` element's frame in global points.
pub fn place(
    spec: &Spec,
    map: Option<&Mapping>,
    element: Option<[f64; 4]>,
    accent: Rgba,
    born: f64,
) -> Result<Drawing, String> {
    let shape = spec.shape();
    let mut d = Drawing {
        shape,
        id: spec.id.clone(),
        color: spec.color.unwrap_or(accent),
        width: spec
            .width
            .map_or(if shape == Shape::Marker { 14.0 } else { 2.5 }, f64::from),
        keep: spec.keep,
        text: spec.text.clone(),
        step: spec.step,
        straight: spec.straight,
        rect: None,
        points: Vec::new(),
        on_element: element.is_some(),
        born,
    };
    if let Some(r) = element {
        d.rect = Some(r);
        return Ok(d);
    }
    if spec.nums.is_empty() {
        return Ok(d); // a free answer
    }
    let m = map.ok_or("no_frame_mapping")?;
    let at = |x: i64, y: i64| m.to_global(x, y);
    let n = &spec.nums;
    match shape {
        Shape::Box | Shape::Ellipse | Shape::Erase => {
            at(n[0], n[1])?;
            at(n[0] + n[2] - 1, n[1] + n[3] - 1)?;
            d.rect = Some(m.rect_to_global([n[0], n[1], n[2], n[3]]));
        }
        Shape::Circle => {
            let (cx, cy) = at(n[0], n[1])?;
            let r = n[2] as f64 * m.region[2] / m.frame[0] as f64;
            d.rect = Some([cx - r, cy - r, 2.0 * r, 2.0 * r]);
        }
        Shape::Line | Shape::Arrow => d.points = vec![at(n[0], n[1])?, at(n[2], n[3])?],
        Shape::Stroke => {
            d.points = n.chunks(2).map(|p| at(p[0], p[1])).collect::<Result<_, _>>()?;
        }
        Shape::Pen | Shape::Marker => {
            let (mut x, mut y) = (n[0], n[1]);
            d.points.push(at(x, y)?);
            for mv in n[2..].chunks(2) {
                x += mv[0];
                y += mv[1];
                d.points.push(at(x, y)?);
            }
        }
        _ => {
            let (x, y) = at(n[0], n[1])?;
            d.rect = Some([x, y, 0.0, 0.0]);
        }
    }
    Ok(d)
}

/// How text in a [`Part::Text`] box keeps its place when the overlay fits
/// the box to the measured text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextStyle {
    /// One line on a dark pill (labels, plain text).
    Label,
    /// Wrapped lines on a dark card (cards and answers).
    Card,
    /// The digit of a step badge, centred, no backdrop.
    Badge,
}

/// What the overlay paints, in global points. Text boxes are the most a
/// text may take; the overlay may shrink them to the measured text (never
/// grow them), so the password-field check on these boxes holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    /// A rounded rect: outlined with `stroke` (0: none) and/or filled.
    Rect {
        r: [f64; 4],
        radius: f64,
        stroke: f64,
        color: Rgba,
        fill: Option<Rgba>,
    },
    /// An ellipse in `r`, outlined and/or filled.
    Ellipse {
        r: [f64; 4],
        stroke: f64,
        color: Rgba,
        fill: Option<Rgba>,
    },
    /// An open polyline with round joins and caps.
    Path {
        pts: Vec<(f64, f64)>,
        stroke: f64,
        color: Rgba,
    },
    Text {
        r: [f64; 4],
        text: String,
        style: TextStyle,
        /// Font size in pixels.
        size: f64,
        align: Align,
        /// Accent bar colour (labels and cards).
        accent: Rgba,
    },
}

impl Part {
    /// What it covers, `[x, y, w, h]`, strokes included.
    pub fn extent(&self) -> [f64; 4] {
        match self {
            Part::Rect { r, stroke, .. } | Part::Ellipse { r, stroke, .. } => inflate(*r, stroke / 2.0 + 1.0),
            Part::Path { pts, stroke, .. } => inflate(bounds_of(pts), stroke / 2.0 + 1.0),
            Part::Text { r, .. } => *r,
        }
    }
}

pub fn inflate(r: [f64; 4], by: f64) -> [f64; 4] {
    [r[0] - by, r[1] - by, r[2] + 2.0 * by, r[3] + 2.0 * by]
}

pub fn union(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    let x = a[0].min(b[0]);
    let y = a[1].min(b[1]);
    [
        x,
        y,
        (a[0] + a[2]).max(b[0] + b[2]) - x,
        (a[1] + a[3]).max(b[1] + b[3]) - y,
    ]
}

pub fn intersects(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

fn bounds_of(pts: &[(f64, f64)]) -> [f64; 4] {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for &(x, y) in pts {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    [x0, y0, x1 - x0, y1 - y0]
}

/// Keep a box inside the display, shifting it (and shrinking it last).
fn clamp_into(r: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    let w = r[2].min(b[2]);
    let h = r[3].min(b[3]);
    let x = r[0].min(b[0] + b[2] - w).max(b[0]);
    let y = r[1].min(b[1] + b[3] - h).max(b[1]);
    [x, y, w, h]
}

/// Text box sizes at scale `k` (font px, padding): the most a text may take. Wide enough for
/// Segoe UI at these sizes (about 0.55 em per character on average).
pub const LABEL_PX: f64 = 14.0;
const CHAR_EM: f64 = 0.62;
const LINE: f64 = 1.45;
pub const PAD_X: f64 = 10.0;
pub const PAD_Y: f64 = 6.0;
const CARD_W: f64 = 360.0;
const ANSWER_W: f64 = 440.0;
const MAX_LABEL_W: f64 = 560.0;

fn label_box(text: &str, k: f64) -> (f64, f64) {
    let chars = text.chars().count() as f64;
    let w = (chars * LABEL_PX * CHAR_EM + 2.0 * PAD_X + 4.0).min(MAX_LABEL_W) * k;
    (w, (LABEL_PX * LINE + 2.0 * PAD_Y) * k)
}

fn card_box(text: &str, width: f64, k: f64) -> (f64, f64) {
    let per_line = ((width - 2.0 * PAD_X - 6.0) / (LABEL_PX * CHAR_EM)).max(1.0);
    let lines: f64 = text
        .split('\n')
        .map(|p| (p.chars().count() as f64 / per_line).ceil().max(1.0))
        .sum();
    let widest = text.split('\n').map(|p| p.chars().count()).max().unwrap_or(0) as f64;
    let w = (widest * LABEL_PX * CHAR_EM + 2.0 * PAD_X + 10.0).min(width);
    (w * k, (lines * LABEL_PX * LINE + 2.0 * PAD_Y + 6.0) * k)
}

/// Markdown of an answer card as plain lines: headings, emphasis, code
/// fences and bullets kept readable without a renderer.
pub fn plain_markdown(md: &str) -> String {
    md.lines()
        .filter(|l| !l.trim_start().starts_with("```"))
        .map(|l| {
            let t = l.trim_start_matches('#').trim_start();
            let t = if l.starts_with('#') { t } else { l };
            let t = t
                .strip_prefix("- ")
                .or_else(|| t.strip_prefix("* "))
                .map_or_else(|| t.to_string(), |r| format!("\u{2022} {r}"));
            t.replace("**", "").replace('`', "")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn text_part(r: [f64; 4], text: &str, style: TextStyle, k: f64, align: Align, accent: Rgba) -> Part {
    Part::Text {
        r,
        text: text.to_string(),
        style,
        size: LABEL_PX * k,
        align,
        accent,
    }
}

/// A label pill whose left edge is at `x`, centred on `y`.
fn label_at(text: &str, x: f64, y: f64, k: f64, b: [f64; 4], accent: Rgba) -> Part {
    let (w, h) = label_box(text, k);
    text_part(
        clamp_into([x, y - h / 2.0, w, h], b),
        text,
        TextStyle::Label,
        k,
        Align::Left,
        accent,
    )
}

/// A label pill centred under `(x, y)`.
fn label_under(text: &str, x: f64, y: f64, k: f64, b: [f64; 4], accent: Rgba) -> Part {
    let (w, h) = label_box(text, k);
    text_part(
        clamp_into([x - w / 2.0, y, w, h], b),
        text,
        TextStyle::Label,
        k,
        Align::Center,
        accent,
    )
}

/// An arrowhead at `head` coming from `from`.
fn head(from: (f64, f64), head: (f64, f64), size: f64) -> Vec<(f64, f64)> {
    let (dx, dy) = (head.0 - from.0, head.1 - from.1);
    let len = (dx * dx + dy * dy).sqrt().max(1e-6);
    let (ux, uy) = (dx / len, dy / len);
    let wing = |s: f64| {
        (
            head.0 - ux * size + s * -uy * size * 0.6,
            head.1 - uy * size + s * ux * size * 0.6,
        )
    };
    vec![wing(1.0), head, wing(-1.0)]
}

/// A gentle curve from `a` to `b` (quadratic, bent to the left of travel).
fn curve(a: (f64, f64), b: (f64, f64)) -> Vec<(f64, f64)> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let c = ((a.0 + b.0) / 2.0 + dy * 0.18, (a.1 + b.1) / 2.0 - dx * 0.18);
    (0..=16)
        .map(|i| {
            let t = i as f64 / 16.0;
            let u = 1.0 - t;
            (
                u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0,
                u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1,
            )
        })
        .collect()
}

/// Corner cutting (two Chaikin passes), ends kept: a smoothed freehand path.
fn smooth(pts: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut p = pts.to_vec();
    for _ in 0..2 {
        if p.len() < 3 {
            break;
        }
        let mut q = vec![p[0]];
        for w in p.windows(2) {
            let (a, b) = (w[0], w[1]);
            q.push((0.75 * a.0 + 0.25 * b.0, 0.75 * a.1 + 0.25 * b.1));
            q.push((0.25 * a.0 + 0.75 * b.0, 0.25 * a.1 + 0.75 * b.1));
        }
        q.push(*p.last().unwrap());
        p = q;
    }
    p
}

/// Everything one drawing paints, at display scale `k`, kept inside `b`.
pub fn layout(d: &Drawing, k: f64, b: [f64; 4]) -> Vec<Part> {
    let c = d.color;
    let w = d.width * k;
    let mut out = Vec::new();
    let r = d.rect.unwrap_or([b[0] + b[2] / 2.0, b[1] + b[3] / 2.0, 0.0, 0.0]);
    let (cx, cy) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    let label = d.text.as_deref().filter(|_| d.shape.takes_label());
    match d.shape {
        Shape::Box => {
            let rr = if d.on_element { inflate(r, 4.0 * k) } else { r };
            out.push(Part::Rect {
                r: rr,
                radius: 6.0 * k,
                stroke: w,
                color: c,
                fill: None,
            });
            if let Some(t) = label {
                let (lw, lh) = label_box(t, k);
                let above = rr[1] - lh - 6.0 * k;
                let y = if above >= b[1] { above } else { rr[1] + rr[3] + 6.0 * k };
                out.push(text_part(
                    clamp_into([rr[0], y, lw, lh], b),
                    t,
                    TextStyle::Label,
                    k,
                    Align::Left,
                    c,
                ));
            }
        }
        Shape::Circle | Shape::Ellipse => {
            let rr = if !d.on_element {
                r
            } else if d.shape == Shape::Circle {
                let rad = r[2].max(r[3]) / 2.0 + 6.0 * k;
                [cx - rad, cy - rad, 2.0 * rad, 2.0 * rad]
            } else {
                inflate(r, 6.0 * k)
            };
            out.push(Part::Ellipse {
                r: rr,
                stroke: w,
                color: c,
                fill: None,
            });
            if let Some(t) = label {
                out.push(label_under(t, cx, rr[1] + rr[3] + 6.0 * k, k, b, c));
            }
        }
        Shape::Line | Shape::Arrow => {
            let (a, h) = if d.on_element {
                // Pointing at the element's left edge from up-left (from the
                // right when there is no room on the left).
                let tip = (r[0] - 6.0 * k, cy);
                let from_left = tip.0 - 96.0 * k >= b[0];
                if from_left {
                    ((tip.0 - 96.0 * k, tip.1 - 56.0 * k), tip)
                } else {
                    let tip = (r[0] + r[2] + 6.0 * k, cy);
                    ((tip.0 + 96.0 * k, tip.1 - 56.0 * k), tip)
                }
            } else {
                (d.points[0], d.points[1])
            };
            let path = if d.shape == Shape::Arrow && !d.straight {
                curve(a, h)
            } else {
                vec![a, h]
            };
            let before = path[path.len() - 2];
            out.push(Part::Path {
                pts: path,
                stroke: w,
                color: c,
            });
            if d.shape == Shape::Arrow {
                out.push(Part::Path {
                    pts: head(before, h, (10.0 * k).max(w * 3.0)),
                    stroke: w,
                    color: c,
                });
            }
            if let Some(t) = label {
                out.push(label_under(t, a.0, a.1 + 8.0 * k, k, b, c));
            }
        }
        Shape::Stroke | Shape::Pen | Shape::Marker => {
            let color = if d.shape == Shape::Marker {
                [c[0], c[1], c[2], c[3].min(0x66)]
            } else {
                c
            };
            out.push(Part::Path {
                pts: smooth(&d.points),
                stroke: w,
                color,
            });
        }
        Shape::Step => {
            // At the point, or on an element's top-left corner.
            let (x, y) = (r[0], r[1]);
            let rad = 13.0 * k;
            let disc = [x - rad, y - rad, 2.0 * rad, 2.0 * rad];
            out.push(Part::Ellipse {
                r: disc,
                stroke: 2.0 * k,
                color: theme::BACKDROP,
                fill: Some(c),
            });
            let n = d.step.unwrap_or(1).to_string();
            out.push(text_part(disc, &n, TextStyle::Badge, k, Align::Center, c));
            if let Some(t) = label {
                out.push(label_at(t, x + rad + 6.0 * k, y, k, b, c));
            }
        }
        Shape::Point => {
            let (x, y) = (cx, cy);
            if d.on_element {
                out.push(Part::Rect {
                    r: inflate(r, 4.0 * k),
                    radius: 6.0 * k,
                    stroke: 2.0 * k,
                    color: c,
                    fill: None,
                });
            }
            let rad = 14.0 * k;
            out.push(Part::Ellipse {
                r: [x - rad, y - rad, 2.0 * rad, 2.0 * rad],
                stroke: 2.0 * k,
                color: c,
                fill: Some([c[0], c[1], c[2], 0x26]),
            });
            let dot = 3.0 * k;
            out.push(Part::Ellipse {
                r: [x - dot, y - dot, 2.0 * dot, 2.0 * dot],
                stroke: 0.0,
                color: c,
                fill: Some(c),
            });
            for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                out.push(Part::Path {
                    pts: vec![
                        (x + dx * (rad + 3.0 * k), y + dy * (rad + 3.0 * k)),
                        (x + dx * (rad + 9.0 * k), y + dy * (rad + 9.0 * k)),
                    ],
                    stroke: 2.0 * k,
                    color: c,
                });
            }
            if let Some(t) = label {
                let below = if d.on_element {
                    r[1] + r[3] + 8.0 * k
                } else {
                    y + rad + 12.0 * k
                };
                out.push(label_under(t, x, below, k, b, c));
            }
        }
        Shape::Label | Shape::Text => {
            let t = d.text.as_deref().unwrap_or_default();
            let (x, y) = if d.on_element {
                (r[0] + r[2] + 8.0 * k, cy)
            } else {
                (r[0], r[1])
            };
            out.push(label_at(t, x, y, k, b, c));
        }
        Shape::Card | Shape::Answer => {
            let raw = d.text.as_deref().unwrap_or_default();
            let t = if d.shape == Shape::Answer {
                plain_markdown(raw)
            } else {
                raw.to_string()
            };
            let width = if d.shape == Shape::Answer { ANSWER_W } else { CARD_W };
            let (cw, ch) = card_box(&t, width, k);
            let ch = ch.min(b[3] - 48.0 * k);
            let (x, y, align) = if d.rect.is_none() {
                (b[0] + b[2] - cw - 24.0 * k, b[1] + 24.0 * k, Align::Right)
            } else if d.on_element {
                (r[0], r[1] + r[3] + 8.0 * k, Align::Left)
            } else {
                (r[0], r[1], Align::Left)
            };
            out.push(text_part(
                clamp_into([x, y, cw, ch], b),
                &t,
                TextStyle::Card,
                k,
                align,
                c,
            ));
        }
        Shape::Erase | Shape::Clear => {}
    }
    out
}

/// The most a drawing covers on screen (its parts, strokes and text boxes).
pub fn ink(parts: &[Part], k: f64) -> Option<[f64; 4]> {
    parts
        .iter()
        .map(Part::extent)
        .reduce(union)
        .map(|r| inflate(r, 4.0 * k))
}

/// True when a drawing covering `ink` would cover part of a password field.
pub fn covers_secure(ink: [f64; 4], fields: &[[f64; 4]]) -> bool {
    fields.iter().any(|f| intersects(*f, ink))
}

/// The drawings on screen: limits, ids, fading.
#[derive(Debug, Clone, Default)]
pub struct Store {
    items: Vec<Drawing>,
}

impl Store {
    pub fn items(&self) -> &[Drawing] {
        &self.items
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
    /// Add one drawing: a drawing with the same id is replaced; a ninth
    /// kept one is refused (`draw_limit`); over 24 the oldest not kept goes.
    pub fn add(&mut self, d: Drawing) -> Result<(), String> {
        if let Some(id) = &d.id {
            self.items.retain(|o| o.id.as_ref() != Some(id));
        }
        if d.keep && self.items.iter().filter(|o| o.keep).count() >= MAX_KEPT {
            return Err(format!("draw_limit: at most {MAX_KEPT} kept drawings; erase one first"));
        }
        self.items.push(d);
        while self.items.len() > MAX_ON_SCREEN {
            match self.items.iter().position(|o| !o.keep) {
                Some(i) => {
                    self.items.remove(i);
                }
                None => break,
            }
        }
        Ok(())
    }
    pub fn erase_id(&mut self, id: &str) -> bool {
        let before = self.items.len();
        self.items.retain(|o| o.id.as_deref() != Some(id));
        self.items.len() != before
    }
    /// Erase every drawing whose place touches `area` (global points).
    pub fn erase_touching(&mut self, area: [f64; 4]) -> bool {
        let before = self.items.len();
        self.items.retain(|o| {
            let r = match (o.rect, o.points.is_empty()) {
                (_, false) => bounds_of(&o.points),
                (Some(r), true) => r,
                (None, true) => return true,
            };
            !intersects(inflate(r, 1.0), area)
        });
        self.items.len() != before
    }
    /// Remove everything; returns the ids that had one.
    pub fn clear(&mut self) -> Vec<String> {
        self.items.drain(..).filter_map(|d| d.id).collect()
    }
    /// Drop drawings older than [`LIFE_S`] that are not kept. True when any went.
    pub fn prune(&mut self, now: f64) -> bool {
        let before = self.items.len();
        self.items.retain(|d| d.keep || now - d.born < LIFE_S);
        self.items.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: Mapping = Mapping {
        region: [100.0, 50.0, 640.0, 400.0],
        frame: [1280, 800],
    };
    const B: [f64; 4] = [0.0, 0.0, 1920.0, 1080.0];

    #[test]
    fn parses_the_canonical_lines() {
        let s = parse(r#"box 10 20 30 40 "Save" @save color=red keep width=3"#).unwrap();
        assert_eq!(s.shape(), Shape::Box);
        assert_eq!(s.nums, [10, 20, 30, 40]);
        assert_eq!(s.text.as_deref(), Some("Save"));
        assert_eq!(s.id.as_deref(), Some("save"));
        assert_eq!(s.color, named_color("red"));
        assert!(s.keep);
        assert_eq!(s.width, Some(3));
        assert_eq!(parse("highlight 1 2 3 4").unwrap().shape(), Shape::Box);
        assert_eq!(parse("step 3 #7 \"Next\"").unwrap().step, Some(3));
        assert_eq!(parse("step 3 #7 \"Next\"").unwrap().element, Some(7));
        assert!(parse("arrow 1 1 9 9 straight").unwrap().straight);
        assert_eq!(parse("erase @save").unwrap().id.as_deref(), Some("save"));
        assert_eq!(
            parse(r#"card 5 5 "line one\nline two""#).unwrap().text.as_deref(),
            Some("line one\nline two")
        );
        assert_eq!(
            parse("box 1 2 3 4 color=#FF00FF80").unwrap().color,
            Some([0xFF, 0, 0xFF, 0x80])
        );
        assert_eq!(parse(r#"answer "The **menu**""#).unwrap().nums, Vec::<i64>::new());
        assert_eq!(parse("point 4 5 \"here\"").unwrap().shape(), Shape::Point);
        assert_eq!(parse("clear").unwrap().shape(), Shape::Clear);
        assert_eq!(parse("pen 10 10 5 0 0 5 icon=pencil speed=fast").unwrap().nums.len(), 6);
    }

    #[test]
    fn refuses_bad_lines() {
        for bad in [
            "box 1 2 3",
            "box 1 2 0 4",
            "circle 1 2 0",
            "line 1 1 1 1",
            "step 0 1 1",
            "step 100 1 1",
            "label 1 2",
            "stroke 1 2",
            "erase 1 2 3 4 @x",
            "box 1 2 3 4 color=#FF00FF10",
            "box 1 2 3 4 colour=plaid",
            "box 1 2 3 4 width=25",
            "line #3",
            r#"label 1 2 "cut"#,
            "box 1 2 3 4 sideways",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        let long = format!("label 1 1 \"{}\"", "a".repeat(MAX_LABEL + 1));
        assert!(parse(&long).is_err());
        assert_eq!(
            parse(r#"label 1 1 "a\nb""#).unwrap().text.as_deref(),
            Some("a b"),
            "a label is one line, as on the Mac"
        );
    }

    #[test]
    fn draw_lines_are_told_apart_from_the_pointer_lane() {
        assert!(is_draw_line("box 1 2 3 4"));
        assert!(is_draw_line("point 10 20"));
        assert!(is_draw_line("point #3 \"Save\""));
        assert!(!is_draw_line("point \"Click Apply\""));
        assert!(!is_draw_line("click 1 2"));
        assert!(!is_draw_line("say \"hi\""));
    }

    #[test]
    fn places_frame_pixels_with_the_click_mapping() {
        // A box's corners are pixel edges; a point is the pixel's centre, as a click.
        let d = place(&parse("box 0 0 1280 800").unwrap(), Some(&MAP), None, theme::BLUE, 0.0).unwrap();
        assert_eq!(d.rect, Some(MAP.region));
        let p = place(&parse("point 640 360").unwrap(), Some(&MAP), None, theme::BLUE, 0.0).unwrap();
        let (x, y) = MAP.to_global(640, 360).unwrap();
        assert_eq!(p.rect, Some([x, y, 0.0, 0.0]));
        let c = place(
            &parse("circle 640 400 100").unwrap(),
            Some(&MAP),
            None,
            theme::BLUE,
            0.0,
        )
        .unwrap();
        assert_eq!(c.rect.unwrap()[2], 100.0, "radius scaled like the frame");
        assert!(place(&parse("box 1200 0 100 10").unwrap(), Some(&MAP), None, theme::BLUE, 0.0).is_err());
        assert!(place(&parse("point 1 1").unwrap(), None, None, theme::BLUE, 0.0).is_err());
        let pen = place(
            &parse("pen 10 10 10 0 0 10").unwrap(),
            Some(&MAP),
            None,
            theme::BLUE,
            0.0,
        )
        .unwrap();
        assert_eq!(pen.points.len(), 3);
        assert!(
            place(&parse("pen 1270 10 20 0").unwrap(), Some(&MAP), None, theme::BLUE, 0.0).is_err(),
            "ink that runs off the frame"
        );
        let free = place(&parse(r#"answer "hi""#).unwrap(), None, None, theme::BLUE, 0.0).unwrap();
        assert_eq!(free.rect, None);
    }

    #[test]
    fn layout_stays_on_the_display_and_text_boxes_bound_the_text() {
        let d = place(
            &parse(r#"box 0 0 40 20 "A long label for the save button""#).unwrap(),
            Some(&MAP),
            None,
            theme::BLUE,
            0.0,
        )
        .unwrap();
        for k in [1.0, 1.5, 2.0] {
            let parts = layout(&d, k, B);
            assert_eq!(parts.len(), 2);
            for p in &parts {
                let e = p.extent();
                assert!(e[0] >= B[0] - 4.0 * k && e[1] >= B[1] - 4.0 * k, "{p:?}");
            }
            let Part::Text { r, .. } = &parts[1] else { panic!() };
            assert!(r[2] >= 32.0 * 14.0 * 0.55 * k, "room for the text at scale {k}");
        }
        let answer = place(&parse(r#"answer "Hi""#).unwrap(), None, None, theme::BLUE, 0.0).unwrap();
        let Part::Text { r, align, .. } = &layout(&answer, 1.0, B)[0] else {
            panic!()
        };
        assert_eq!(*align, Align::Right);
        assert!(r[0] + r[2] <= B[2] - 23.0, "top right of the display");
    }

    #[test]
    fn a_drawing_over_a_password_field_is_caught_by_its_ink() {
        let field = [[300.0, 300.0, 200.0, 30.0]];
        let near = place(&parse("label 0 0 \"x\"").unwrap(), Some(&MAP), None, theme::BLUE, 0.0).unwrap();
        let ink_of = |d: &Drawing| ink(&layout(d, 1.0, B), 1.0).unwrap();
        assert!(!covers_secure(ink_of(&near), &field));
        // A label left of the field whose text runs over it.
        let mut over = near.clone();
        over.rect = Some([250.0, 315.0, 0.0, 0.0]);
        over.text = Some("a label long enough to run over".into());
        assert!(covers_secure(ink_of(&over), &field));
    }

    #[test]
    fn the_store_keeps_limits_ids_and_lifetimes() {
        let d = |id: Option<&str>, keep: bool, born: f64| Drawing {
            shape: Shape::Box,
            id: id.map(String::from),
            color: theme::BLUE,
            width: 2.0,
            keep,
            text: None,
            step: None,
            straight: false,
            rect: Some([0.0, 0.0, 10.0, 10.0]),
            points: Vec::new(),
            on_element: false,
            born,
        };
        let mut s = Store::default();
        s.add(d(Some("a"), false, 0.0)).unwrap();
        s.add(d(Some("a"), false, 1.0)).unwrap();
        assert_eq!(s.items().len(), 1, "same id replaces");
        for i in 0..MAX_KEPT {
            s.add(d(Some(&format!("k{i}")), true, 0.0)).unwrap();
        }
        assert!(s.add(d(None, true, 0.0)).unwrap_err().starts_with("draw_limit"));
        for _ in 0..40 {
            s.add(d(None, false, 2.0)).unwrap();
        }
        assert_eq!(s.items().len(), MAX_ON_SCREEN);
        assert_eq!(s.items().iter().filter(|o| o.keep).count(), MAX_KEPT, "kept ones stay");
        assert!(s.prune(10.0));
        assert_eq!(s.items().len(), MAX_KEPT, "the rest fade after 6 s");
        assert!(s.erase_id("k0"));
        assert!(s.erase_touching([5.0, 5.0, 1.0, 1.0]));
        assert!(s.is_empty());
    }

    #[test]
    fn answers_read_as_plain_lines() {
        assert_eq!(
            plain_markdown("# Title\n- one\n**bold** `code`\n```\nx\n```"),
            "Title\n\u{2022} one\nbold code\nx"
        );
    }
}
