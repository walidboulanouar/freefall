//! Overlay state, limits, secure-field rejection, fade timing, and events.

use std::fmt;

use crate::colors::{CANOPY_ACCENT, Rgba};
use crate::parser::{DrawCommand, ElementRef, ParseError, ParsedDraw, Rect, parse_line};

/// Maximum drawings allowed on screen at once (oldest non-kept evicted first).
pub const MAX_DRAWINGS: usize = 24;

/// Maximum `keep` drawings allowed at once (beyond this returns `draw_limit`).
pub const MAX_KEPT: usize = 8;

/// Default lifetime in seconds for non-kept drawings.
pub const DEFAULT_LIFETIME_SECS: f64 = 6.0;

/// Default fade-out duration at the end of a non-kept drawing's lifetime (matches macOS DrawGeometry.swift).
pub const DEFAULT_FADE_OUT_SECS: f64 = 0.8;

/// Default stroke width in points when not specified.
pub const DEFAULT_WIDTH: f64 = 3.0;

/// Default ink speed in points per second (`normal`).
pub const DEFAULT_SPEED: f64 = 600.0;

/// Errors returned when applying a draw command to [`OverlayState`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DrawError {
    /// Drawing is turned off by the user (`draw_paused`).
    Paused,
    /// Target overlaps a secure (password) text field (`draw_secure_field`).
    SecureField,
    /// Exceeded the `keep` drawing limit (`draw_limit`).
    LimitReached,
    /// Invalid `x-draw` syntax (`bad_command`).
    Parse(ParseError),
}

impl DrawError {
    /// Protocol `CommandResult.error` code.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Paused => "draw_paused",
            Self::SecureField => "draw_secure_field",
            Self::LimitReached => "draw_limit",
            Self::Parse(_) => "bad_command",
        }
    }
}

impl fmt::Display for DrawError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Paused => write!(f, "drawing is paused by the user"),
            Self::SecureField => write!(f, "cannot draw over a secure text field"),
            Self::LimitReached => write!(f, "maximum number of kept drawings ({MAX_KEPT}) reached"),
            Self::Parse(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for DrawError {}

impl From<ParseError> for DrawError {
    fn from(value: ParseError) -> Self {
        Self::Parse(value)
    }
}

/// Event kind matching protocol `draw.event.kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DrawEventKind {
    Cleared,
    Dismissed,
    Moved,
    Paused,
    Resumed,
}

impl DrawEventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cleared => "cleared",
            Self::Dismissed => "dismissed",
            Self::Moved => "moved",
            Self::Paused => "paused",
            Self::Resumed => "resumed",
        }
    }
}

/// Event origin matching protocol `draw.event.by`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DrawEventBy {
    User,
    Client,
}

impl DrawEventBy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Client => "client",
        }
    }
}

/// A `draw.event` emitted from client to brain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawEvent {
    pub kind: DrawEventKind,
    pub ids: Vec<String>,
    pub by: DrawEventBy,
}

impl DrawEvent {
    pub fn cleared(ids: Vec<String>, by: DrawEventBy) -> Self {
        Self {
            kind: DrawEventKind::Cleared,
            ids,
            by,
        }
    }

    pub fn dismissed(ids: Vec<String>) -> Self {
        Self {
            kind: DrawEventKind::Dismissed,
            ids,
            by: DrawEventBy::User,
        }
    }

    pub fn moved(ids: Vec<String>) -> Self {
        Self {
            kind: DrawEventKind::Moved,
            ids,
            by: DrawEventBy::Client,
        }
    }

    pub fn paused(by: DrawEventBy) -> Self {
        Self {
            kind: DrawEventKind::Paused,
            ids: Vec::new(),
            by,
        }
    }

    pub fn resumed(by: DrawEventBy) -> Self {
        Self {
            kind: DrawEventKind::Resumed,
            ids: Vec::new(),
            by,
        }
    }
}

/// Outcome of successfully applying an `x-draw` command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplyOutcome {
    Added {
        uid: u64,
        id: Option<String>,
        evicted: Vec<Option<String>>,
    },
    Replaced {
        uid: u64,
        id: String,
    },
    Erased {
        count: usize,
        ids: Vec<String>,
    },
    Cleared {
        count: usize,
        ids: Vec<String>,
    },
}

impl ApplyOutcome {
    /// Protocol `observed.via` value for all draw acknowledgements.
    pub fn observed_via(&self) -> &'static str {
        "overlay"
    }
}

/// A single active drawing on the overlay.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing {
    pub uid: u64,
    pub id: Option<String>,
    pub command: DrawCommand,
    pub color: Rgba,
    pub keep: bool,
    pub icon: Option<String>,
    pub width: f64,
    pub speed: f64,
    pub straight: bool,
    pub created_at: f64,
    pub expires_at: Option<f64>,
    pub element: Option<ElementRef>,
    pub bounds: Option<Rect>,
}

impl Drawing {
    /// Computes the current opacity in `0.0..=1.0` at timestamp `now`.
    pub fn opacity(&self, now: f64, fade_out_secs: f64) -> f64 {
        let Some(expires_at) = self.expires_at else {
            return 1.0;
        };
        if now >= expires_at {
            return 0.0;
        }
        if fade_out_secs <= 0.0 {
            return 1.0;
        }
        let fade_start = expires_at - fade_out_secs;
        if now <= fade_start {
            1.0
        } else {
            ((expires_at - now) / fade_out_secs).clamp(0.0, 1.0)
        }
    }

    /// Returns `true` if this non-kept drawing has expired at `now`.
    pub fn is_expired(&self, now: f64) -> bool {
        self.expires_at.is_some_and(|exp| now >= exp)
    }
}

/// Client-side state for the Freefall `x-draw` overlay.
#[derive(Debug, Clone)]
pub struct OverlayState {
    drawings: Vec<Drawing>,
    secure_fields: Vec<Rect>,
    paused: bool,
    lifetime_secs: f64,
    fade_out_secs: f64,
    next_uid: u64,
}

impl Default for OverlayState {
    fn default() -> Self {
        Self::new()
    }
}

impl OverlayState {
    /// Creates an empty overlay state with protocol default timing (6.0s lifetime).
    pub fn new() -> Self {
        Self {
            drawings: Vec::new(),
            secure_fields: Vec::new(),
            paused: false,
            lifetime_secs: DEFAULT_LIFETIME_SECS,
            fade_out_secs: DEFAULT_FADE_OUT_SECS,
            next_uid: 1,
        }
    }

    /// Creates an overlay state with custom lifetime and fade-out durations.
    pub fn with_timing(lifetime_secs: f64, fade_out_secs: f64) -> Self {
        Self {
            lifetime_secs: lifetime_secs.max(0.0),
            fade_out_secs: fade_out_secs.max(0.0),
            ..Self::new()
        }
    }

    /// Active drawings currently on screen.
    pub fn drawings(&self) -> &[Drawing] {
        &self.drawings
    }

    /// Number of active drawings with `keep = true`.
    pub fn kept_count(&self) -> usize {
        self.drawings.iter().filter(|d| d.keep).count()
    }

    /// Configured lifetime for non-kept drawings.
    pub fn lifetime_secs(&self) -> f64 {
        self.lifetime_secs
    }

    /// Configured fade-out window duration.
    pub fn fade_out_secs(&self) -> f64 {
        self.fade_out_secs
    }

    /// Whether drawing is currently paused by the user.
    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// Pauses or resumes drawing and returns the corresponding `draw.event`.
    pub fn set_paused(&mut self, paused: bool) -> DrawEvent {
        self.paused = paused;
        if paused {
            DrawEvent::paused(DrawEventBy::User)
        } else {
            DrawEvent::resumed(DrawEventBy::User)
        }
    }

    /// Sets the current secure (password) text field rectangles.
    pub fn set_secure_fields(&mut self, rects: Vec<Rect>) {
        self.secure_fields = rects;
    }

    /// Current secure text field rectangles.
    pub fn secure_fields(&self) -> &[Rect] {
        &self.secure_fields
    }

    /// Clears stored secure text field rectangles.
    pub fn clear_secure_fields(&mut self) {
        self.secure_fields.clear();
    }

    /// Parses and applies a raw `x-draw` line at timestamp `now`.
    pub fn apply_line(&mut self, line: &str, now: f64) -> Result<ApplyOutcome, DrawError> {
        let parsed = parse_line(line)?;
        self.apply(parsed, now)
    }

    /// Applies an already-parsed `x-draw` command at timestamp `now`.
    pub fn apply(&mut self, parsed: ParsedDraw, now: f64) -> Result<ApplyOutcome, DrawError> {
        self.apply_with_element_resolver(parsed, now, |_| None)
    }

    /// Applies a parsed `x-draw` command, resolving `#N` element bounds for secure-field checks
    /// and hit testing.
    pub fn apply_with_element_resolver(
        &mut self,
        parsed: ParsedDraw,
        now: f64,
        resolve_element: impl Fn(ElementRef) -> Option<Rect>,
    ) -> Result<ApplyOutcome, DrawError> {
        // Always prune expired drawings before applying limits.
        self.tick(now);

        match &parsed.command {
            DrawCommand::Clear => {
                let ids: Vec<String> = self
                    .drawings
                    .iter()
                    .filter_map(|d| d.id.clone())
                    .collect();
                let count = self.drawings.len();
                self.drawings.clear();
                return Ok(ApplyOutcome::Cleared { count, ids });
            }
            DrawCommand::EraseId { id } => {
                let before = self.drawings.len();
                let mut removed_ids = Vec::new();
                self.drawings.retain(|d| {
                    if d.id.as_deref() == Some(id.as_str()) {
                        if let Some(i) = &d.id {
                            removed_ids.push(i.clone());
                        }
                        false
                    } else {
                        true
                    }
                });
                return Ok(ApplyOutcome::Erased {
                    count: before - self.drawings.len(),
                    ids: removed_ids,
                });
            }
            DrawCommand::EraseRect { rect } => {
                let before = self.drawings.len();
                let mut removed_ids = Vec::new();
                self.drawings.retain(|d| {
                    let hit = d.bounds.as_ref().is_some_and(|b| b.intersects(rect));
                    if hit {
                        if let Some(i) = &d.id {
                            removed_ids.push(i.clone());
                        }
                        false
                    } else {
                        true
                    }
                });
                return Ok(ApplyOutcome::Erased {
                    count: before - self.drawings.len(),
                    ids: removed_ids,
                });
            }
            _ => {}
        }

        if self.paused {
            return Err(DrawError::Paused);
        }

        let element = parsed.command.element_ref();
        let bounds = parsed
            .command
            .static_bounds()
            .or_else(|| element.and_then(&resolve_element));

        if let Some(b) = &bounds
            && self.secure_fields.iter().any(|sf| sf.intersects(b))
        {
            return Err(DrawError::SecureField);
        }

        let keep = parsed.options.keep;
        let expires_at = if keep {
            None
        } else {
            Some(now + self.lifetime_secs)
        };

        let existing_idx = parsed
            .options
            .id
            .as_deref()
            .and_then(|id| self.drawings.iter().position(|d| d.id.as_deref() == Some(id)));

        if let Some(idx) = existing_idx {
            let was_kept = self.drawings[idx].keep;
            if keep && !was_kept && self.kept_count() >= MAX_KEPT {
                return Err(DrawError::LimitReached);
            }
            let uid = self.next_uid;
            self.next_uid += 1;
            let id = parsed.options.id.clone().unwrap_or_default();
            self.drawings[idx] = Drawing {
                uid,
                id: parsed.options.id,
                command: parsed.command,
                color: parsed.options.color.unwrap_or(CANOPY_ACCENT),
                keep,
                icon: parsed.options.icon,
                width: parsed.options.width.unwrap_or(DEFAULT_WIDTH),
                speed: parsed.options.speed.unwrap_or(DEFAULT_SPEED),
                straight: parsed.options.straight,
                created_at: now,
                expires_at,
                element,
                bounds,
            };
            return Ok(ApplyOutcome::Replaced { uid, id });
        }

        if keep && self.kept_count() >= MAX_KEPT {
            return Err(DrawError::LimitReached);
        }

        let mut evicted = Vec::new();
        while self.drawings.len() >= MAX_DRAWINGS {
            let Some(pos) = self.drawings.iter().position(|d| !d.keep) else {
                return Err(DrawError::LimitReached);
            };
            let removed = self.drawings.remove(pos);
            evicted.push(removed.id);
        }

        let uid = self.next_uid;
        self.next_uid += 1;
        let id = parsed.options.id;
        self.drawings.push(Drawing {
            uid,
            id: id.clone(),
            command: parsed.command,
            color: parsed.options.color.unwrap_or(CANOPY_ACCENT),
            keep,
            icon: parsed.options.icon,
            width: parsed.options.width.unwrap_or(DEFAULT_WIDTH),
            speed: parsed.options.speed.unwrap_or(DEFAULT_SPEED),
            straight: parsed.options.straight,
            created_at: now,
            expires_at,
            element,
            bounds,
        });

        Ok(ApplyOutcome::Added { uid, id, evicted })
    }

    /// Removes expired non-kept drawings at timestamp `now`. Returns the number removed.
    pub fn tick(&mut self, now: f64) -> usize {
        let before = self.drawings.len();
        self.drawings.retain(|d| !d.is_expired(now));
        before - self.drawings.len()
    }

    /// Computes opacity for a specific drawing by `uid` at timestamp `now`.
    pub fn opacity_of(&self, uid: u64, now: f64) -> Option<f64> {
        self.drawings
            .iter()
            .find(|d| d.uid == uid)
            .map(|d| d.opacity(now, self.fade_out_secs))
    }

    /// Dismisses a single drawing by `@id` (user click/context menu).
    pub fn dismiss_by_id(&mut self, id: &str) -> Option<DrawEvent> {
        let idx = self
            .drawings
            .iter()
            .position(|d| d.id.as_deref() == Some(id))?;
        let removed = self.drawings.remove(idx);
        let ids = removed.id.into_iter().collect();
        Some(DrawEvent::dismissed(ids))
    }

    /// Handles a single Escape key press: clears all drawings and emits `DrawEventKind::Cleared`.
    pub fn on_single_escape(&mut self) -> DrawEvent {
        let ids: Vec<String> = self
            .drawings
            .iter()
            .filter_map(|d| d.id.clone())
            .collect();
        self.drawings.clear();
        DrawEvent::cleared(ids, DrawEventBy::User)
    }

    /// Emits a `moved` event for the given drawing `@id`s when their host window/element moves.
    pub fn moved_event(ids: Vec<String>) -> DrawEvent {
        DrawEvent::moved(ids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_color_is_canopy_and_ack_via_overlay() {
        let mut s = OverlayState::new();
        let outcome = s.apply_line("box 10 20 100 50", 0.0).unwrap();
        assert_eq!(outcome.observed_via(), "overlay");
        assert_eq!(s.drawings().len(), 1);
        assert_eq!(s.drawings()[0].color, CANOPY_ACCENT);
    }

    #[test]
    fn paused_rejects_drawing_but_allows_clear_and_erase() {
        let mut s = OverlayState::new();
        s.apply_line("box 0 0 10 10 @a", 0.0).unwrap();
        let ev = s.set_paused(true);
        assert_eq!(ev.kind, DrawEventKind::Paused);
        assert_eq!(ev.by, DrawEventBy::User);

        let err = s.apply_line("box 20 20 10 10", 1.0).unwrap_err();
        assert_eq!(err, DrawError::Paused);
        assert_eq!(err.code(), "draw_paused");

        let erased = s.apply_line("erase @a", 1.0).unwrap();
        assert_eq!(
            erased,
            ApplyOutcome::Erased {
                count: 1,
                ids: vec!["a".into()]
            }
        );

        let ev = s.set_paused(false);
        assert_eq!(ev.kind, DrawEventKind::Resumed);
        assert!(s.apply_line("box 20 20 10 10", 2.0).is_ok());
    }

    #[test]
    fn secure_field_blocks_overlapping_coords_and_elements() {
        let mut s = OverlayState::new();
        s.set_secure_fields(vec![Rect::new(100.0, 100.0, 200.0, 40.0)]);

        let err = s.apply_line("box 150 110 50 20", 0.0).unwrap_err();
        assert_eq!(err, DrawError::SecureField);
        assert_eq!(err.code(), "draw_secure_field");

        assert!(s.apply_line("box 0 0 50 50", 0.0).is_ok());

        let parsed = parse_line("box #9").unwrap();
        let err = s
            .apply_with_element_resolver(parsed, 0.0, |e| {
                (e.n == 9).then_some(Rect::new(120.0, 105.0, 80.0, 30.0))
            })
            .unwrap_err();
        assert_eq!(err, DrawError::SecureField);
    }

    #[test]
    fn id_replacement_replaces_in_place() {
        let mut s = OverlayState::new();
        let first = s.apply_line("box 0 0 50 50 @btn red", 0.0).unwrap();
        assert!(matches!(first, ApplyOutcome::Added { .. }));

        let second = s.apply_line("circle 100 100 25 @btn blue", 1.0).unwrap();
        assert!(matches!(
            second,
            ApplyOutcome::Replaced { ref id, .. } if id == "btn"
        ));
        assert_eq!(s.drawings().len(), 1);
        assert_eq!(s.drawings()[0].color, crate::colors::named_color("blue").unwrap());
    }

    #[test]
    fn max_drawings_evicts_oldest_non_kept_first() {
        let mut s = OverlayState::new();
        s.apply_line("box 0 0 10 10 @kept keep", 0.0).unwrap();
        for i in 1..MAX_DRAWINGS {
            s.apply_line(&format!("box {i} 0 10 10 @d{i}"), 0.0)
                .unwrap();
        }
        assert_eq!(s.drawings().len(), MAX_DRAWINGS);

        let outcome = s.apply_line("box 99 0 10 10 @new", 0.5).unwrap();
        assert_eq!(s.drawings().len(), MAX_DRAWINGS);
        assert!(matches!(
            outcome,
            ApplyOutcome::Added { evicted, .. } if evicted == vec![Some("d1".into())]
        ));
        assert!(s.drawings().iter().any(|d| d.id.as_deref() == Some("kept")));
        assert!(!s.drawings().iter().any(|d| d.id.as_deref() == Some("d1")));
    }

    #[test]
    fn max_kept_returns_draw_limit() {
        let mut s = OverlayState::new();
        for i in 0..MAX_KEPT {
            s.apply_line(&format!("box {i} 0 10 10 @k{i} keep"), 0.0)
                .unwrap();
        }
        let err = s.apply_line("box 99 0 10 10 @overflow keep", 0.0).unwrap_err();
        assert_eq!(err, DrawError::LimitReached);
        assert_eq!(err.code(), "draw_limit");

        // Replacing an existing kept id is allowed.
        assert!(s.apply_line("box 0 0 20 20 @k0 keep", 1.0).is_ok());
        assert_eq!(s.kept_count(), MAX_KEPT);

        // Promoting a non-kept drawing to kept when at limit fails.
        s.apply_line("box 50 50 10 10 @temp", 1.0).unwrap();
        let err = s.apply_line("box 50 50 10 10 @temp keep", 1.0).unwrap_err();
        assert_eq!(err, DrawError::LimitReached);
    }

    #[test]
    fn erase_rect_and_clear() {
        let mut s = OverlayState::new();
        s.apply_line("box 10 10 50 50 @inside", 0.0).unwrap();
        s.apply_line("box 300 300 50 50 @outside", 0.0).unwrap();

        let erased = s.apply_line("erase 0 0 100 100", 0.0).unwrap();
        assert_eq!(
            erased,
            ApplyOutcome::Erased {
                count: 1,
                ids: vec!["inside".into()],
            }
        );
        assert_eq!(s.drawings().len(), 1);

        let cleared = s.apply_line("clear", 0.0).unwrap();
        assert_eq!(
            cleared,
            ApplyOutcome::Cleared {
                count: 1,
                ids: vec!["outside".into()],
            }
        );
        assert!(s.drawings().is_empty());
    }

    #[test]
    fn fade_opacity_and_tick_expiry() {
        let mut s = OverlayState::new();
        let added = s.apply_line("box 0 0 10 10 @fade", 10.0).unwrap();
        let kept = s.apply_line("box 20 0 10 10 @stay keep", 10.0).unwrap();
        let (ApplyOutcome::Added { uid: fade_uid, .. }, ApplyOutcome::Added { uid: stay_uid, .. }) =
            (added, kept)
        else {
            panic!("expected Added");
        };

        assert_eq!(s.opacity_of(fade_uid, 10.0), Some(1.0));
        assert_eq!(s.opacity_of(fade_uid, 15.2), Some(1.0));
        let mid = s.opacity_of(fade_uid, 15.6).unwrap();
        assert!((mid - 0.5).abs() < 1e-6, "expected ~0.5, got {mid}");
        assert_eq!(s.opacity_of(fade_uid, 16.0), Some(0.0));
        assert_eq!(s.opacity_of(stay_uid, 100.0), Some(1.0));

        assert_eq!(s.tick(16.0), 1);
        assert_eq!(s.drawings().len(), 1);
        assert_eq!(s.drawings()[0].uid, stay_uid);
    }

    #[test]
    fn single_escape_clears_and_emits_cleared_event() {
        let mut s = OverlayState::new();
        s.apply_line("box 0 0 10 10 @a keep", 0.0).unwrap();
        s.apply_line("circle 50 50 10 @b", 0.0).unwrap();

        let ev = s.on_single_escape();
        assert_eq!(ev.kind, DrawEventKind::Cleared);
        assert_eq!(ev.by, DrawEventBy::User);
        assert_eq!(ev.ids, vec!["a".to_string(), "b".to_string()]);
        assert!(s.drawings().is_empty());
    }

    #[test]
    fn moved_event_helper() {
        let ev = OverlayState::moved_event(vec!["save".into()]);
        assert_eq!(ev.kind, DrawEventKind::Moved);
        assert_eq!(ev.by, DrawEventBy::Client);
        assert_eq!(ev.ids, vec!["save".to_string()]);
    }
}
