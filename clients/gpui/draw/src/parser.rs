//! Parser for all Freefall `x-draw` commands and options.

use std::fmt;

use crate::colors::{Rgba, named_color, parse_color};

/// A 2D point in frame pixel coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

/// An axis-aligned rectangle in frame pixel coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    pub fn from_center(cx: f64, cy: f64, r: f64) -> Self {
        Self {
            x: cx - r,
            y: cy - r,
            w: r * 2.0,
            h: r * 2.0,
        }
    }

    pub fn from_points(points: &[Point]) -> Option<Self> {
        let first = points.first()?;
        let (mut min_x, mut max_x) = (first.x, first.x);
        let (mut min_y, mut max_y) = (first.y, first.y);
        for p in &points[1..] {
            if p.x < min_x {
                min_x = p.x;
            }
            if p.x > max_x {
                max_x = p.x;
            }
            if p.y < min_y {
                min_y = p.y;
            }
            if p.y > max_y {
                max_y = p.y;
            }
        }
        Some(Self {
            x: min_x,
            y: min_y,
            w: max_x - min_x,
            h: max_y - min_y,
        })
    }

    pub fn right(&self) -> f64 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }

    pub fn contains_point(&self, p: Point) -> bool {
        p.x >= self.x && p.x <= self.right() && p.y >= self.y && p.y <= self.bottom()
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        self.x < other.right()
            && self.right() > other.x
            && self.y < other.bottom()
            && self.bottom() > other.y
    }
}

/// A reference to an element `#N` (`N >= 1`) in the named accessibility table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ElementRef {
    pub n: u32,
}

/// A positional target: either frame coordinates or an element reference.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Point(Point),
    Element(ElementRef),
}

/// A rectangular target: either frame coordinates or an element reference.
#[derive(Debug, Clone, PartialEq)]
pub enum BoundsTarget {
    Rect(Rect),
    Element(ElementRef),
}

/// A circle target: either center + radius or an element reference.
#[derive(Debug, Clone, PartialEq)]
pub enum CircleTarget {
    Center { x: f64, y: f64, r: f64 },
    Element(ElementRef),
}

/// An arrow target: either endpoints or an element reference.
#[derive(Debug, Clone, PartialEq)]
pub enum ArrowTarget {
    Coords { from: Point, to: Point },
    Element(ElementRef),
}

/// Target for an `answer` card.
#[derive(Debug, Clone, PartialEq)]
pub enum AnswerTarget {
    Floating,
    Point(Point),
    Element(ElementRef),
}

/// Options parsed from an `x-draw` command line.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DrawOptions {
    pub id: Option<String>,
    pub color: Option<Rgba>,
    pub keep: bool,
    pub icon: Option<String>,
    pub width: Option<f64>,
    pub speed: Option<f64>,
    pub straight: bool,
}

/// A parsed `x-draw` command.
#[derive(Debug, Clone, PartialEq)]
pub enum DrawCommand {
    Box {
        target: BoundsTarget,
        label: Option<String>,
    },
    Circle {
        target: CircleTarget,
        label: Option<String>,
    },
    Ellipse {
        target: BoundsTarget,
        label: Option<String>,
    },
    Line {
        from: Point,
        to: Point,
    },
    Arrow {
        target: ArrowTarget,
        label: Option<String>,
    },
    Stroke {
        points: Vec<Point>,
    },
    Step {
        k: u8,
        target: Target,
        label: Option<String>,
    },
    Label {
        target: Target,
        text: String,
    },
    Card {
        target: Target,
        text: String,
    },
    Text {
        pos: Point,
        text: String,
    },
    Pen {
        start: Point,
        deltas: Vec<Point>,
    },
    Marker {
        start: Point,
        deltas: Vec<Point>,
    },
    Point {
        pos: Point,
        label: Option<String>,
    },
    EraseId {
        id: String,
    },
    EraseRect {
        rect: Rect,
    },
    Clear,
    Answer {
        target: AnswerTarget,
        markdown: String,
    },
}

impl DrawCommand {
    /// Returns the element reference this command is anchored to, if any.
    pub fn element_ref(&self) -> Option<ElementRef> {
        match self {
            Self::Box {
                target: BoundsTarget::Element(e),
                ..
            }
            | Self::Ellipse {
                target: BoundsTarget::Element(e),
                ..
            } => Some(*e),
            Self::Circle {
                target: CircleTarget::Element(e),
                ..
            } => Some(*e),
            Self::Arrow {
                target: ArrowTarget::Element(e),
                ..
            } => Some(*e),
            Self::Step {
                target: Target::Element(e),
                ..
            }
            | Self::Label {
                target: Target::Element(e),
                ..
            }
            | Self::Card {
                target: Target::Element(e),
                ..
            } => Some(*e),
            Self::Answer {
                target: AnswerTarget::Element(e),
                ..
            } => Some(*e),
            _ => None,
        }
    }

    /// Computes an approximate bounding rectangle in frame coordinates when not anchored solely to `#N`.
    pub fn static_bounds(&self) -> Option<Rect> {
        match self {
            Self::Box {
                target: BoundsTarget::Rect(r),
                ..
            }
            | Self::Ellipse {
                target: BoundsTarget::Rect(r),
                ..
            } => Some(*r),
            Self::Circle {
                target: CircleTarget::Center { x, y, r },
                ..
            } => Some(Rect::from_center(*x, *y, *r)),
            Self::Line { from, to }
            | Self::Arrow {
                target: ArrowTarget::Coords { from, to },
                ..
            } => Rect::from_points(&[*from, *to]),
            Self::Stroke { points } => Rect::from_points(points),
            Self::Step {
                target: Target::Point(p),
                ..
            }
            | Self::Label {
                target: Target::Point(p),
                ..
            }
            | Self::Card {
                target: Target::Point(p),
                ..
            }
            | Self::Text { pos: p, .. }
            | Self::Point { pos: p, .. }
            | Self::Answer {
                target: AnswerTarget::Point(p),
                ..
            } => Some(Rect::new(p.x, p.y, 1.0, 1.0)),
            Self::Pen { start, deltas } | Self::Marker { start, deltas } => {
                let mut pts = Vec::with_capacity(deltas.len() + 1);
                let mut cur = *start;
                pts.push(cur);
                for d in deltas {
                    cur = Point::new(cur.x + d.x, cur.y + d.y);
                    pts.push(cur);
                }
                Rect::from_points(&pts)
            }
            Self::EraseRect { rect } => Some(*rect),
            Self::Box { .. }
            | Self::Ellipse { .. }
            | Self::Circle { .. }
            | Self::Arrow { .. }
            | Self::Step { .. }
            | Self::Label { .. }
            | Self::Card { .. }
            | Self::Answer { .. }
            | Self::EraseId { .. }
            | Self::Clear => None,
        }
    }
}

/// Complete result of parsing one `x-draw` line.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedDraw {
    pub command: DrawCommand,
    pub options: DrawOptions,
}

/// Errors returned when parsing an `x-draw` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    Empty,
    UnknownCommand(String),
    MissingArgument {
        command: &'static str,
        expected: &'static str,
    },
    InvalidNumber(String),
    InvalidElementRef(String),
    InvalidId(String),
    InvalidColor(String),
    InvalidWidth(String),
    InvalidSpeed(String),
    InvalidOption(String),
    UnterminatedString,
    InvalidStep(String),
    InvalidPointCount {
        command: &'static str,
        count: usize,
        min: usize,
        max: usize,
    },
    InvalidTextLength {
        command: &'static str,
        len: usize,
        min: usize,
        max: usize,
    },
    InvalidRect {
        command: &'static str,
        detail: &'static str,
    },
    InvalidRadius(String),
    UnexpectedToken(String),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "empty draw command"),
            Self::UnknownCommand(cmd) => write!(f, "unknown draw command: {cmd}"),
            Self::MissingArgument { command, expected } => {
                write!(f, "{command}: missing argument ({expected})")
            }
            Self::InvalidNumber(s) => write!(f, "invalid number: {s}"),
            Self::InvalidElementRef(s) => write!(f, "invalid element reference: {s}"),
            Self::InvalidId(s) => write!(f, "invalid @id (must be 1..=24 of [A-Za-z0-9_-]): {s}"),
            Self::InvalidColor(s) => write!(f, "invalid color: {s}"),
            Self::InvalidWidth(s) => write!(f, "invalid width (must be 1..=24): {s}"),
            Self::InvalidSpeed(s) => {
                write!(f, "invalid speed (must be slow|normal|fast or 50..=4000): {s}")
            }
            Self::InvalidOption(s) => write!(f, "invalid option: {s}"),
            Self::UnterminatedString => write!(f, "unterminated quoted string"),
            Self::InvalidStep(s) => write!(f, "invalid step number (must be 1..=99): {s}"),
            Self::InvalidPointCount {
                command,
                count,
                min,
                max,
            } => write!(f, "{command}: got {count} items, expected {min}..={max}"),
            Self::InvalidTextLength {
                command,
                len,
                min,
                max,
            } => write!(f, "{command}: text length {len}, expected {min}..={max}"),
            Self::InvalidRect { command, detail } => write!(f, "{command}: invalid rect ({detail})"),
            Self::InvalidRadius(s) => write!(f, "invalid radius (must be > 0): {s}"),
            Self::UnexpectedToken(s) => write!(f, "unexpected token: {s}"),
        }
    }
}

impl std::error::Error for ParseError {}

#[derive(Debug, Clone)]
enum Token {
    Word(String),
    Quoted(String),
}

fn tokenize(input: &str) -> Result<Vec<Token>, ParseError> {
    let mut tokens = Vec::new();
    let mut chars = input.chars().peekable();

    while let Some(&ch) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
            continue;
        }
        if ch == '"' {
            chars.next(); // consume opening quote
            let mut s = String::new();
            let mut closed = false;
            while let Some(c) = chars.next() {
                if c == '\\' {
                    match chars.next() {
                        Some('n') => s.push('\n'),
                        Some('r') => s.push('\r'),
                        Some('t') => s.push('\t'),
                        Some('"') => s.push('"'),
                        Some('\\') => s.push('\\'),
                        Some(other) => {
                            s.push('\\');
                            s.push(other);
                        }
                        None => return Err(ParseError::UnterminatedString),
                    }
                } else if c == '"' {
                    closed = true;
                    break;
                } else {
                    s.push(c);
                }
            }
            if !closed {
                return Err(ParseError::UnterminatedString);
            }
            tokens.push(Token::Quoted(s));
        } else {
            let mut w = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() {
                    break;
                }
                w.push(c);
                chars.next();
            }
            tokens.push(Token::Word(w));
        }
    }

    Ok(tokens)
}

/// Validates a draw `@id` string (1..=24 characters in `[A-Za-z0-9_-]`).
pub fn is_valid_id(id: &str) -> bool {
    let len = id.len();
    (1..=24).contains(&len)
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn parse_num(tok: &Token) -> Result<f64, ParseError> {
    match tok {
        Token::Word(w) => {
            let v: f64 = w.parse().map_err(|_| ParseError::InvalidNumber(w.clone()))?;
            if v.is_finite() {
                Ok(v)
            } else {
                Err(ParseError::InvalidNumber(w.clone()))
            }
        }
        Token::Quoted(q) => Err(ParseError::InvalidNumber(q.clone())),
    }
}

fn parse_element_ref(w: &str) -> Result<ElementRef, ParseError> {
    let rest = w
        .strip_prefix('#')
        .ok_or_else(|| ParseError::InvalidElementRef(w.to_string()))?;
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ParseError::InvalidElementRef(w.to_string()));
    }
    let n: u32 = rest
        .parse()
        .map_err(|_| ParseError::InvalidElementRef(w.to_string()))?;
    if n == 0 {
        return Err(ParseError::InvalidElementRef(w.to_string()));
    }
    Ok(ElementRef { n })
}

fn parse_speed(value: &str) -> Result<f64, ParseError> {
    match value.to_ascii_lowercase().as_str() {
        "slow" => Ok(200.0),
        "normal" => Ok(600.0),
        "fast" => Ok(1400.0),
        _ => {
            let v: f64 = value
                .parse()
                .map_err(|_| ParseError::InvalidSpeed(value.to_string()))?;
            if v.is_finite() && (50.0..=4000.0).contains(&v) {
                Ok(v)
            } else {
                Err(ParseError::InvalidSpeed(value.to_string()))
            }
        }
    }
}

fn try_parse_option(word: &str, opts: &mut DrawOptions) -> Result<bool, ParseError> {
    if let Some(id) = word.strip_prefix('@') {
        if !is_valid_id(id) {
            return Err(ParseError::InvalidId(id.to_string()));
        }
        opts.id = Some(id.to_string());
        return Ok(true);
    }
    if let Some(val) = word.strip_prefix("color=") {
        let c = parse_color(val).ok_or_else(|| ParseError::InvalidColor(val.to_string()))?;
        opts.color = Some(c);
        return Ok(true);
    }
    if let Some(val) = word.strip_prefix("icon=") {
        if val.is_empty() || val.len() > 64 {
            return Err(ParseError::InvalidOption(word.to_string()));
        }
        opts.icon = Some(val.to_string());
        return Ok(true);
    }
    if let Some(val) = word.strip_prefix("width=") {
        let w: f64 = val
            .parse()
            .map_err(|_| ParseError::InvalidWidth(val.to_string()))?;
        if !w.is_finite() || !(1.0..=24.0).contains(&w) {
            return Err(ParseError::InvalidWidth(val.to_string()));
        }
        opts.width = Some(w);
        return Ok(true);
    }
    if let Some(val) = word.strip_prefix("speed=") {
        opts.speed = Some(parse_speed(val)?);
        return Ok(true);
    }
    match word {
        "keep" => {
            opts.keep = true;
            return Ok(true);
        }
        "straight" => {
            opts.straight = true;
            return Ok(true);
        }
        _ => {}
    }
    if let Some(c) = named_color(word) {
        opts.color = Some(c);
        return Ok(true);
    }
    Ok(false)
}

/// Separates trailing/interleaved option words from positional arguments.
/// Quoted tokens are always positional.
fn extract_options(tokens: &[Token]) -> Result<(Vec<&Token>, DrawOptions), ParseError> {
    let mut positional = Vec::new();
    let mut opts = DrawOptions::default();

    for tok in tokens {
        match tok {
            Token::Word(w) => {
                if try_parse_option(w, &mut opts)? {
                    continue;
                }
                positional.push(tok);
            }
            Token::Quoted(_) => positional.push(tok),
        }
    }

    Ok((positional, opts))
}

fn validate_text_len(
    command: &'static str,
    text: &str,
    min: usize,
    max: usize,
) -> Result<(), ParseError> {
    let len = text.chars().count();
    if len < min || len > max {
        return Err(ParseError::InvalidTextLength {
            command,
            len,
            min,
            max,
        });
    }
    Ok(())
}

fn take_optional_label(
    command: &'static str,
    rest: &[&Token],
) -> Result<Option<String>, ParseError> {
    match rest {
        [] => Ok(None),
        [Token::Quoted(s)] => {
            validate_text_len(command, s, 1, 120)?;
            Ok(Some(s.clone()))
        }
        [Token::Word(w)] => Err(ParseError::UnexpectedToken(w.clone())),
        [_, second, ..] => {
            let s = match second {
                Token::Word(w) => w.clone(),
                Token::Quoted(q) => q.clone(),
            };
            Err(ParseError::UnexpectedToken(s))
        }
    }
}

fn parse_rect_args(command: &'static str, args: &[&Token]) -> Result<Rect, ParseError> {
    if args.len() < 4 {
        return Err(ParseError::MissingArgument {
            command,
            expected: "X Y W H",
        });
    }
    let x = parse_num(args[0])?;
    let y = parse_num(args[1])?;
    let w = parse_num(args[2])?;
    let h = parse_num(args[3])?;
    if w <= 0.0 || h <= 0.0 {
        return Err(ParseError::InvalidRect {
            command,
            detail: "width and height must be > 0",
        });
    }
    Ok(Rect::new(x, y, w, h))
}

fn parse_bounds_and_label(
    command: &'static str,
    args: &[&Token],
) -> Result<(BoundsTarget, Option<String>), ParseError> {
    let first = args.first().ok_or(ParseError::MissingArgument {
        command,
        expected: "X Y W H | #N",
    })?;
    if let Token::Word(w) = first
        && w.starts_with('#')
    {
        let elem = parse_element_ref(w)?;
        let label = take_optional_label(command, &args[1..])?;
        return Ok((BoundsTarget::Element(elem), label));
    }
    let rect = parse_rect_args(command, args)?;
    let label = take_optional_label(command, &args[4..])?;
    Ok((BoundsTarget::Rect(rect), label))
}

fn parse_target_and_text(
    command: &'static str,
    args: &[&Token],
    min_len: usize,
    max_len: usize,
) -> Result<(Target, String), ParseError> {
    let first = args.first().ok_or(ParseError::MissingArgument {
        command,
        expected: "X Y \"text\" | #N \"text\"",
    })?;
    if let Token::Word(w) = first
        && w.starts_with('#')
    {
        let elem = parse_element_ref(w)?;
        let text_tok = args.get(1).ok_or(ParseError::MissingArgument {
            command,
            expected: "\"text\"",
        })?;
        let text = match text_tok {
            Token::Quoted(s) => s.clone(),
            Token::Word(s) => return Err(ParseError::UnexpectedToken(s.clone())),
        };
        if args.len() > 2 {
            let s = match args[2] {
                Token::Word(w) => w.clone(),
                Token::Quoted(q) => q.clone(),
            };
            return Err(ParseError::UnexpectedToken(s));
        }
        validate_text_len(command, &text, min_len, max_len)?;
        return Ok((Target::Element(elem), text));
    }
    if args.len() < 3 {
        return Err(ParseError::MissingArgument {
            command,
            expected: "X Y \"text\"",
        });
    }
    let x = parse_num(args[0])?;
    let y = parse_num(args[1])?;
    let text = match args[2] {
        Token::Quoted(s) => s.clone(),
        Token::Word(s) => return Err(ParseError::UnexpectedToken(s.clone())),
    };
    if args.len() > 3 {
        let s = match args[3] {
            Token::Word(w) => w.clone(),
            Token::Quoted(q) => q.clone(),
        };
        return Err(ParseError::UnexpectedToken(s));
    }
    validate_text_len(command, &text, min_len, max_len)?;
    Ok((Target::Point(Point::new(x, y)), text))
}

fn parse_ink_moves(
    command: &'static str,
    args: &[&Token],
) -> Result<(Point, Vec<Point>), ParseError> {
    if args.len() < 2 {
        return Err(ParseError::MissingArgument {
            command,
            expected: "X Y DX DY [...]",
        });
    }
    let start = Point::new(parse_num(args[0])?, parse_num(args[1])?);
    let rest = &args[2..];
    if rest.len() % 2 != 0 {
        return Err(ParseError::MissingArgument {
            command,
            expected: "DX DY pairs",
        });
    }
    let count = rest.len() / 2;
    if !(1..=64).contains(&count) {
        return Err(ParseError::InvalidPointCount {
            command,
            count,
            min: 1,
            max: 64,
        });
    }
    let mut deltas = Vec::with_capacity(count);
    for pair in rest.chunks_exact(2) {
        deltas.push(Point::new(parse_num(pair[0])?, parse_num(pair[1])?));
    }
    Ok((start, deltas))
}

/// Parses a single `x-draw` command line.
pub fn parse_line(line: &str) -> Result<ParsedDraw, ParseError> {
    let tokens = tokenize(line.trim())?;
    let first = tokens.first().ok_or(ParseError::Empty)?;
    let cmd_name = match first {
        Token::Word(w) => w.to_ascii_lowercase(),
        Token::Quoted(q) => return Err(ParseError::UnknownCommand(q.clone())),
    };
    let rest = &tokens[1..];

    // Special case: `erase @id` must keep `@id` as positional rather than an option.
    if cmd_name == "erase" {
        if rest.len() == 1
            && let Token::Word(w) = &rest[0]
            && let Some(id) = w.strip_prefix('@')
        {
            if !is_valid_id(id) {
                return Err(ParseError::InvalidId(id.to_string()));
            }
            return Ok(ParsedDraw {
                command: DrawCommand::EraseId { id: id.to_string() },
                options: DrawOptions::default(),
            });
        }
        let (args, opts) = extract_options(rest)?;
        let rect = parse_rect_args("erase", &args)?;
        if args.len() > 4 {
            let s = match args[4] {
                Token::Word(w) => w.clone(),
                Token::Quoted(q) => q.clone(),
            };
            return Err(ParseError::UnexpectedToken(s));
        }
        return Ok(ParsedDraw {
            command: DrawCommand::EraseRect { rect },
            options: opts,
        });
    }

    let (args, opts) = extract_options(rest)?;

    let command = match cmd_name.as_str() {
        "box" | "highlight" => {
            let (target, label) = parse_bounds_and_label("box", &args)?;
            DrawCommand::Box { target, label }
        }
        "ellipse" => {
            let (target, label) = parse_bounds_and_label("ellipse", &args)?;
            DrawCommand::Ellipse { target, label }
        }
        "circle" => {
            let first = args.first().ok_or(ParseError::MissingArgument {
                command: "circle",
                expected: "X Y R | #N",
            })?;
            if let Token::Word(w) = first
                && w.starts_with('#')
            {
                let elem = parse_element_ref(w)?;
                let label = take_optional_label("circle", &args[1..])?;
                DrawCommand::Circle {
                    target: CircleTarget::Element(elem),
                    label,
                }
            } else {
                if args.len() < 3 {
                    return Err(ParseError::MissingArgument {
                        command: "circle",
                        expected: "X Y R",
                    });
                }
                let x = parse_num(args[0])?;
                let y = parse_num(args[1])?;
                let r = parse_num(args[2])?;
                if r <= 0.0 {
                    return Err(ParseError::InvalidRadius(r.to_string()));
                }
                let label = take_optional_label("circle", &args[3..])?;
                DrawCommand::Circle {
                    target: CircleTarget::Center { x, y, r },
                    label,
                }
            }
        }
        "line" => {
            if args.len() < 4 {
                return Err(ParseError::MissingArgument {
                    command: "line",
                    expected: "X1 Y1 X2 Y2",
                });
            }
            if args.len() > 4 {
                let s = match args[4] {
                    Token::Word(w) => w.clone(),
                    Token::Quoted(q) => q.clone(),
                };
                return Err(ParseError::UnexpectedToken(s));
            }
            DrawCommand::Line {
                from: Point::new(parse_num(args[0])?, parse_num(args[1])?),
                to: Point::new(parse_num(args[2])?, parse_num(args[3])?),
            }
        }
        "arrow" => {
            let first = args.first().ok_or(ParseError::MissingArgument {
                command: "arrow",
                expected: "X1 Y1 X2 Y2 | #N",
            })?;
            if let Token::Word(w) = first
                && w.starts_with('#')
            {
                let elem = parse_element_ref(w)?;
                let label = take_optional_label("arrow", &args[1..])?;
                DrawCommand::Arrow {
                    target: ArrowTarget::Element(elem),
                    label,
                }
            } else {
                if args.len() < 4 {
                    return Err(ParseError::MissingArgument {
                        command: "arrow",
                        expected: "X1 Y1 X2 Y2",
                    });
                }
                let from = Point::new(parse_num(args[0])?, parse_num(args[1])?);
                let to = Point::new(parse_num(args[2])?, parse_num(args[3])?);
                let label = take_optional_label("arrow", &args[4..])?;
                DrawCommand::Arrow {
                    target: ArrowTarget::Coords { from, to },
                    label,
                }
            }
        }
        "stroke" => {
            if args.len() % 2 != 0 {
                return Err(ParseError::MissingArgument {
                    command: "stroke",
                    expected: "X Y coordinate pairs",
                });
            }
            let count = args.len() / 2;
            if !(2..=48).contains(&count) {
                return Err(ParseError::InvalidPointCount {
                    command: "stroke",
                    count,
                    min: 2,
                    max: 48,
                });
            }
            let mut points = Vec::with_capacity(count);
            for pair in args.chunks_exact(2) {
                points.push(Point::new(parse_num(pair[0])?, parse_num(pair[1])?));
            }
            DrawCommand::Stroke { points }
        }
        "step" => {
            let k_tok = args.first().ok_or(ParseError::MissingArgument {
                command: "step",
                expected: "K X Y | K #N",
            })?;
            let k_raw = match k_tok {
                Token::Word(w) => w.clone(),
                Token::Quoted(q) => return Err(ParseError::InvalidStep(q.clone())),
            };
            let k: u8 = k_raw
                .parse()
                .map_err(|_| ParseError::InvalidStep(k_raw.clone()))?;
            if !(1..=99).contains(&k) {
                return Err(ParseError::InvalidStep(k_raw));
            }
            let target_tok = args.get(1).ok_or(ParseError::MissingArgument {
                command: "step",
                expected: "X Y | #N",
            })?;
            if let Token::Word(w) = target_tok
                && w.starts_with('#')
            {
                let elem = parse_element_ref(w)?;
                let label = take_optional_label("step", &args[2..])?;
                DrawCommand::Step {
                    k,
                    target: Target::Element(elem),
                    label,
                }
            } else {
                if args.len() < 3 {
                    return Err(ParseError::MissingArgument {
                        command: "step",
                        expected: "X Y",
                    });
                }
                let x = parse_num(args[1])?;
                let y = parse_num(args[2])?;
                let label = take_optional_label("step", &args[3..])?;
                DrawCommand::Step {
                    k,
                    target: Target::Point(Point::new(x, y)),
                    label,
                }
            }
        }
        "label" => {
            let (target, text) = parse_target_and_text("label", &args, 1, 120)?;
            DrawCommand::Label { target, text }
        }
        "card" => {
            let (target, text) = parse_target_and_text("card", &args, 1, 600)?;
            DrawCommand::Card { target, text }
        }
        "text" => {
            if args.len() < 3 {
                return Err(ParseError::MissingArgument {
                    command: "text",
                    expected: "X Y \"text\"",
                });
            }
            let x = parse_num(args[0])?;
            let y = parse_num(args[1])?;
            let text = match args[2] {
                Token::Quoted(s) => s.clone(),
                Token::Word(s) => return Err(ParseError::UnexpectedToken(s.clone())),
            };
            if args.len() > 3 {
                let s = match args[3] {
                    Token::Word(w) => w.clone(),
                    Token::Quoted(q) => q.clone(),
                };
                return Err(ParseError::UnexpectedToken(s));
            }
            validate_text_len("text", &text, 1, 600)?;
            DrawCommand::Text {
                pos: Point::new(x, y),
                text,
            }
        }
        "pen" => {
            let (start, deltas) = parse_ink_moves("pen", &args)?;
            DrawCommand::Pen { start, deltas }
        }
        "marker" => {
            let (start, deltas) = parse_ink_moves("marker", &args)?;
            DrawCommand::Marker { start, deltas }
        }
        "point" => {
            if args.len() < 2 {
                return Err(ParseError::MissingArgument {
                    command: "point",
                    expected: "X Y",
                });
            }
            let x = parse_num(args[0])?;
            let y = parse_num(args[1])?;
            let label = take_optional_label("point", &args[2..])?;
            DrawCommand::Point {
                pos: Point::new(x, y),
                label,
            }
        }
        "clear" => {
            if !args.is_empty() {
                let s = match args[0] {
                    Token::Word(w) => w.clone(),
                    Token::Quoted(q) => q.clone(),
                };
                return Err(ParseError::UnexpectedToken(s));
            }
            DrawCommand::Clear
        }
        "answer" => match args.as_slice() {
            [Token::Quoted(md)] => {
                validate_text_len("answer", md, 1, 4000)?;
                DrawCommand::Answer {
                    target: AnswerTarget::Floating,
                    markdown: md.clone(),
                }
            }
            [Token::Word(w), Token::Quoted(md)] if w.starts_with('#') => {
                let elem = parse_element_ref(w)?;
                validate_text_len("answer", md, 1, 4000)?;
                DrawCommand::Answer {
                    target: AnswerTarget::Element(elem),
                    markdown: md.clone(),
                }
            }
            [x_tok, y_tok, Token::Quoted(md)] => {
                let x = parse_num(x_tok)?;
                let y = parse_num(y_tok)?;
                validate_text_len("answer", md, 1, 4000)?;
                DrawCommand::Answer {
                    target: AnswerTarget::Point(Point::new(x, y)),
                    markdown: md.clone(),
                }
            }
            [] => {
                return Err(ParseError::MissingArgument {
                    command: "answer",
                    expected: "\"markdown\" | #N \"...\" | X Y \"...\"",
                });
            }
            _ => {
                let s = match args[0] {
                    Token::Word(w) => w.clone(),
                    Token::Quoted(q) => q.clone(),
                };
                return Err(ParseError::UnexpectedToken(s));
            }
        },
        other => return Err(ParseError::UnknownCommand(other.to_string())),
    };

    Ok(ParsedDraw {
        command,
        options: opts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_box_highlight_and_element() {
        let p = parse_line(r#"box 10 20 100 50 "Save" @save color=blue keep width=3"#).unwrap();
        assert_eq!(
            p.command,
            DrawCommand::Box {
                target: BoundsTarget::Rect(Rect::new(10.0, 20.0, 100.0, 50.0)),
                label: Some("Save".into()),
            }
        );
        assert_eq!(p.options.id.as_deref(), Some("save"));
        assert_eq!(p.options.color, named_color("blue"));
        assert!(p.options.keep);
        assert_eq!(p.options.width, Some(3.0));

        let h = parse_line(r#"highlight #4 "Target""#).unwrap();
        assert_eq!(
            h.command,
            DrawCommand::Box {
                target: BoundsTarget::Element(ElementRef { n: 4 }),
                label: Some("Target".into()),
            }
        );
    }

    #[test]
    fn parses_circle_and_ellipse() {
        let c = parse_line(r#"circle 100 200 40 "Here" orange"#).unwrap();
        assert_eq!(
            c.command,
            DrawCommand::Circle {
                target: CircleTarget::Center {
                    x: 100.0,
                    y: 200.0,
                    r: 40.0
                },
                label: Some("Here".into()),
            }
        );
        assert_eq!(c.options.color, named_color("orange"));

        let ce = parse_line("circle #2").unwrap();
        assert_eq!(
            ce.command,
            DrawCommand::Circle {
                target: CircleTarget::Element(ElementRef { n: 2 }),
                label: None,
            }
        );

        let e = parse_line("ellipse 5 10 80 40").unwrap();
        assert_eq!(
            e.command,
            DrawCommand::Ellipse {
                target: BoundsTarget::Rect(Rect::new(5.0, 10.0, 80.0, 40.0)),
                label: None,
            }
        );

        let ee = parse_line(r#"ellipse #7 "Oval""#).unwrap();
        assert_eq!(
            ee.command,
            DrawCommand::Ellipse {
                target: BoundsTarget::Element(ElementRef { n: 7 }),
                label: Some("Oval".into()),
            }
        );
    }

    #[test]
    fn parses_line_and_arrow() {
        let l = parse_line("line 0 0 120 80 width=2").unwrap();
        assert_eq!(
            l.command,
            DrawCommand::Line {
                from: Point::new(0.0, 0.0),
                to: Point::new(120.0, 80.0),
            }
        );
        assert_eq!(l.options.width, Some(2.0));

        let a = parse_line(r#"arrow 10 20 300 400 "Click here" straight color=#FF6233"#).unwrap();
        assert_eq!(
            a.command,
            DrawCommand::Arrow {
                target: ArrowTarget::Coords {
                    from: Point::new(10.0, 20.0),
                    to: Point::new(300.0, 400.0),
                },
                label: Some("Click here".into()),
            }
        );
        assert!(a.options.straight);
        assert_eq!(a.options.color, parse_color("#FF6233"));

        let ae = parse_line(r#"arrow #3 "Look""#).unwrap();
        assert_eq!(
            ae.command,
            DrawCommand::Arrow {
                target: ArrowTarget::Element(ElementRef { n: 3 }),
                label: Some("Look".into()),
            }
        );
    }

    #[test]
    fn parses_stroke_and_validates_count() {
        let s = parse_line("stroke 1 2 3 4 5 6 speed=fast").unwrap();
        assert_eq!(
            s.command,
            DrawCommand::Stroke {
                points: vec![
                    Point::new(1.0, 2.0),
                    Point::new(3.0, 4.0),
                    Point::new(5.0, 6.0),
                ],
            }
        );
        assert_eq!(s.options.speed, Some(1400.0));

        assert!(matches!(
            parse_line("stroke 1 2"),
            Err(ParseError::InvalidPointCount {
                command: "stroke",
                count: 1,
                min: 2,
                max: 48
            })
        ));

        let too_many: String = (0..49).map(|i| format!("{i} {i}")).collect::<Vec<_>>().join(" ");
        assert!(matches!(
            parse_line(&format!("stroke {too_many}")),
            Err(ParseError::InvalidPointCount {
                command: "stroke",
                count: 49,
                min: 2,
                max: 48
            })
        ));
    }

    #[test]
    fn parses_step_label_card_text() {
        let st = parse_line(r#"step 1 50 60 "Open menu" icon=cursorarrow"#).unwrap();
        assert_eq!(
            st.command,
            DrawCommand::Step {
                k: 1,
                target: Target::Point(Point::new(50.0, 60.0)),
                label: Some("Open menu".into()),
            }
        );
        assert_eq!(st.options.icon.as_deref(), Some("cursorarrow"));

        let ste = parse_line(r#"step 99 #5 "Done""#).unwrap();
        assert_eq!(
            ste.command,
            DrawCommand::Step {
                k: 99,
                target: Target::Element(ElementRef { n: 5 }),
                label: Some("Done".into()),
            }
        );
        assert!(matches!(parse_line("step 0 10 10"), Err(ParseError::InvalidStep(_))));
        assert!(matches!(parse_line("step 100 10 10"), Err(ParseError::InvalidStep(_))));

        let lbl = parse_line(r#"label 10 20 "Short note""#).unwrap();
        assert_eq!(
            lbl.command,
            DrawCommand::Label {
                target: Target::Point(Point::new(10.0, 20.0)),
                text: "Short note".into(),
            }
        );
        let lbl_long = format!(r#"label 10 20 "{}""#, "a".repeat(121));
        assert!(matches!(
            parse_line(&lbl_long),
            Err(ParseError::InvalidTextLength {
                command: "label",
                len: 121,
                min: 1,
                max: 120
            })
        ));

        let card = parse_line(r#"card #2 "Line 1\nLine 2""#).unwrap();
        assert_eq!(
            card.command,
            DrawCommand::Card {
                target: Target::Element(ElementRef { n: 2 }),
                text: "Line 1\nLine 2".into(),
            }
        );
        let card_long = format!(r#"card 0 0 "{}""#, "b".repeat(601));
        assert!(matches!(
            parse_line(&card_long),
            Err(ParseError::InvalidTextLength {
                command: "card",
                len: 601,
                min: 1,
                max: 600
            })
        ));

        let txt = parse_line(r#"text 40 50 "Hello world""#).unwrap();
        assert_eq!(
            txt.command,
            DrawCommand::Text {
                pos: Point::new(40.0, 50.0),
                text: "Hello world".into(),
            }
        );
    }

    #[test]
    fn parses_pen_marker_point_erase_clear_answer() {
        let pen = parse_line("pen 10 10 5 0 0 5 speed=250").unwrap();
        assert_eq!(
            pen.command,
            DrawCommand::Pen {
                start: Point::new(10.0, 10.0),
                deltas: vec![Point::new(5.0, 0.0), Point::new(0.0, 5.0)],
            }
        );
        assert_eq!(pen.options.speed, Some(250.0));

        let marker = parse_line("marker 20 20 30 0 yellow speed=slow").unwrap();
        assert_eq!(
            marker.command,
            DrawCommand::Marker {
                start: Point::new(20.0, 20.0),
                deltas: vec![Point::new(30.0, 0.0)],
            }
        );
        assert_eq!(marker.options.speed, Some(200.0));
        assert_eq!(marker.options.color, named_color("yellow"));

        let pt = parse_line(r#"point 320 240 "Here""#).unwrap();
        assert_eq!(
            pt.command,
            DrawCommand::Point {
                pos: Point::new(320.0, 240.0),
                label: Some("Here".into()),
            }
        );

        let e_id = parse_line("erase @save").unwrap();
        assert_eq!(
            e_id.command,
            DrawCommand::EraseId {
                id: "save".into()
            }
        );

        let e_rect = parse_line("erase 10 20 30 40").unwrap();
        assert_eq!(
            e_rect.command,
            DrawCommand::EraseRect {
                rect: Rect::new(10.0, 20.0, 30.0, 40.0),
            }
        );

        assert_eq!(parse_line("clear").unwrap().command, DrawCommand::Clear);

        let ans = parse_line(r##"answer "# Heading\n\nBody text""##).unwrap();
        assert_eq!(
            ans.command,
            DrawCommand::Answer {
                target: AnswerTarget::Floating,
                markdown: "# Heading\n\nBody text".into(),
            }
        );
        let ans_el = parse_line(r#"answer #8 "Answer""#).unwrap();
        assert_eq!(
            ans_el.command,
            DrawCommand::Answer {
                target: AnswerTarget::Element(ElementRef { n: 8 }),
                markdown: "Answer".into(),
            }
        );
        let ans_pt = parse_line(r#"answer 100 200 "At point""#).unwrap();
        assert_eq!(
            ans_pt.command,
            DrawCommand::Answer {
                target: AnswerTarget::Point(Point::new(100.0, 200.0)),
                markdown: "At point".into(),
            }
        );
    }

    #[test]
    fn validates_options_and_errors() {
        assert!(matches!(parse_line(""), Err(ParseError::Empty)));
        assert!(matches!(
            parse_line("triangle 1 2 3"),
            Err(ParseError::UnknownCommand(_))
        ));
        assert!(matches!(
            parse_line(r#"box 1 2 3 4 "unterminated"#),
            Err(ParseError::UnterminatedString)
        ));
        assert!(matches!(
            parse_line("box 1 2 3 4 @bad!id"),
            Err(ParseError::InvalidId(_))
        ));
        assert!(matches!(
            parse_line("box 1 2 3 4 @this_id_is_way_too_long_to_be_valid"),
            Err(ParseError::InvalidId(_))
        ));
        assert!(matches!(
            parse_line("box 1 2 3 4 color=chartreuse"),
            Err(ParseError::InvalidColor(_))
        ));
        assert!(matches!(
            parse_line("box 1 2 3 4 width=0"),
            Err(ParseError::InvalidWidth(_))
        ));
        assert!(matches!(
            parse_line("box 1 2 3 4 width=25"),
            Err(ParseError::InvalidWidth(_))
        ));
        assert!(matches!(
            parse_line("pen 0 0 1 1 speed=49"),
            Err(ParseError::InvalidSpeed(_))
        ));
        assert!(matches!(
            parse_line("pen 0 0 1 1 speed=4001"),
            Err(ParseError::InvalidSpeed(_))
        ));
        assert!(matches!(
            parse_line("box 1 2 0 4"),
            Err(ParseError::InvalidRect { .. })
        ));
        assert!(matches!(
            parse_line("circle 10 10 0"),
            Err(ParseError::InvalidRadius(_))
        ));
        assert!(matches!(
            parse_line("box #0"),
            Err(ParseError::InvalidElementRef(_))
        ));
        let pen_too_many: String = (0..65).map(|_| "1 1").collect::<Vec<_>>().join(" ");
        assert!(matches!(
            parse_line(&format!("pen 0 0 {pen_too_many}")),
            Err(ParseError::InvalidPointCount {
                command: "pen",
                count: 65,
                min: 1,
                max: 64
            })
        ));
        let ans_too_long = format!(r#"answer "{}""#, "x".repeat(4001));
        assert!(matches!(
            parse_line(&ans_too_long),
            Err(ParseError::InvalidTextLength {
                command: "answer",
                len: 4001,
                min: 1,
                max: 4000
            })
        ));
    }
}
