//! Pure-Rust Freefall `x-draw` overlay model and parser.
//!
//! Zero GUI or GPU dependencies; implements the `x-draw` section of
//! `protocol/freefall-protocol.v1.json`.

pub mod colors;
pub mod parser;
pub mod state;

pub use colors::{CANOPY_ACCENT, Rgba, named_color, parse_color, parse_hex_color};
pub use parser::{
    AnswerTarget, ArrowTarget, BoundsTarget, CircleTarget, DrawCommand, DrawOptions, ElementRef,
    ParseError, ParsedDraw, Point, Rect, Target, is_valid_id, parse_line,
};
pub use state::{
    ApplyOutcome, DEFAULT_FADE_OUT_SECS, DEFAULT_LIFETIME_SECS, DEFAULT_SPEED, DEFAULT_WIDTH,
    DrawError, DrawEvent, DrawEventBy, DrawEventKind, Drawing, MAX_DRAWINGS, MAX_KEPT,
    OverlayState,
};
