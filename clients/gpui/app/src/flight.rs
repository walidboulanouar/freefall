//! Exact port of macOS `app/Sources/FreefallClient/UI/Flight.swift`.
//!
//! Plans a quadratic Bezier flight arcing over (up the screen) from `start`
//! to `end`, with cubic ease-in-out timing, scale pulse, tangent-aligned tilt
//! (±40° max), speed factor (`CursorSpeed`), and 12 trailing canopy dots.

use crate::theme::{CursorSpeed, buddy};

#[derive(Clone, Copy, Debug)]
pub struct Flight {
    pub start: (f32, f32),
    pub control: (f32, f32),
    pub end: (f32, f32),
    pub duration: f32,
    pub elapsed: f32,
    pub ripple_on_land: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct TrailDot {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub alpha: f32,
}

impl Flight {
    pub fn plan(
        start: (f32, f32),
        end: (f32, f32),
        speed: CursorSpeed,
        ripple_on_land: bool,
    ) -> Self {
        let dx = end.0 - start.0;
        let dy = end.1 - start.1;
        let d = (dx * dx + dy * dy).sqrt().max(0.001);
        let mid_x = (start.0 + end.0) * 0.5;
        let mid_y = (start.1 + end.1) * 0.5;

        // Pick the unit normal pointing up the screen (negative Y).
        let mut nx = -dy / d;
        let mut ny = dx / d;
        if ny > 0.0 || (ny == 0.0 && nx > 0.0) {
            nx = -nx;
            ny = -ny;
        }
        let lift = (d * 0.22).min(110.0);
        let control = (mid_x + nx * lift, mid_y + ny * lift);
        let base_dur = (d / 900.0).clamp(0.55, 1.20);
        let duration = base_dur / speed.factor().max(0.1);

        Self {
            start,
            control,
            end,
            duration,
            elapsed: 0.0,
            ripple_on_land,
        }
    }

    pub fn tick(&mut self, dt: f32) -> bool {
        self.elapsed += dt.max(0.0);
        self.elapsed >= self.duration
    }

    pub fn progress(&self) -> f32 {
        (self.elapsed / self.duration.max(0.001)).clamp(0.0, 1.0)
    }

    pub fn finished(&self) -> bool {
        self.elapsed >= self.duration
    }

    fn ease_in_out_cubic(u: f32) -> f32 {
        if u < 0.5 {
            4.0 * u * u * u
        } else {
            1.0 - (-2.0 * u + 2.0).powi(3) * 0.5
        }
    }

    fn point_at_e(&self, e: f32) -> (f32, f32) {
        let omt = 1.0 - e;
        let a = omt * omt;
        let b = 2.0 * omt * e;
        let c = e * e;
        (
            a * self.start.0 + b * self.control.0 + c * self.end.0,
            a * self.start.1 + b * self.control.1 + c * self.end.1,
        )
    }

    fn tangent_at_e(&self, e: f32) -> (f32, f32) {
        let omt = 1.0 - e;
        (
            2.0 * omt * (self.control.0 - self.start.0) + 2.0 * e * (self.end.0 - self.control.0),
            2.0 * omt * (self.control.1 - self.start.1) + 2.0 * e * (self.end.1 - self.control.1),
        )
    }

    /// Position, tilt (degrees), and scale matching `Flight.pose(at:)`.
    pub fn current_pose(&self) -> ((f32, f32), f32, f32) {
        let u = self.progress();
        let e = Self::ease_in_out_cubic(u);
        let (tx, ty) = self.tangent_at_e(e);
        // The Drop's tip points up-left (-135 deg) at rest.
        let mut angle = ty.atan2(tx).to_degrees() + 135.0;
        while angle > 180.0 {
            angle -= 360.0;
        }
        while angle < -180.0 {
            angle += 360.0;
        }
        let w = (std::f32::consts::PI * u).sin();
        let tilt = (angle * w).clamp(-buddy::MAX_TILT_DEG, buddy::MAX_TILT_DEG);
        (self.point_at_e(e), tilt, 1.0 + 0.12 * w)
    }

    pub fn trail(&self) -> Vec<TrailDot> {
        if self.finished() {
            return Vec::new();
        }
        let n = buddy::TRAIL_SAMPLES;
        let mut out = Vec::with_capacity(n);
        for i in 1..=n {
            let t = self.elapsed - (i as f32) * buddy::TRAIL_STEP_SECS;
            if t <= 0.0 {
                break;
            }
            let u = (t / self.duration.max(0.001)).clamp(0.0, 1.0);
            let (x, y) = self.point_at_e(Self::ease_in_out_cubic(u));
            let k = (i - 1) as f32 / (n - 1).max(1) as f32;
            out.push(TrailDot {
                x,
                y,
                size: 7.0 - 6.0 * k,
                alpha: 0.45 * (1.0 - k),
            });
        }
        out
    }
}
