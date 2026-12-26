//! Freefall design tokens ported directly from
//! `app/Sources/FreefallClient/UI/Theme.swift` and
//! `app/Sources/FreefallApp/OnboardingStyle.swift`.

use gpui::{
    Background, BoxShadow, Hsla, WindowAppearance, hsla, linear_color_stop, linear_gradient,
    point, px, rgba,
};
use serde::{Deserialize, Serialize};

/// Appearance preference: follows the desktop system appearance by default
/// (just like macOS `NSAppearance`), with optional Light/Dark override.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppearancePreference {
    #[default]
    System,
    Light,
    Dark,
}

impl AppearancePreference {
    pub fn resolve(self, window_appearance: WindowAppearance) -> Appearance {
        match self {
            Self::Light => Appearance::Light,
            Self::Dark => Appearance::Dark,
            Self::System => match window_appearance {
                WindowAppearance::Dark | WindowAppearance::VibrantDark => Appearance::Dark,
                WindowAppearance::Light | WindowAppearance::VibrantLight => Appearance::Light,
            },
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Default)]
pub enum Appearance {
    #[default]
    Dark,
    Light,
}

impl Appearance {
    pub fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }
}

/// Convert a 24-bit RGB hex value plus float alpha (0.0..=1.0) into `Hsla`.
pub fn hex(rgb: u32, alpha: f32) -> Hsla {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    rgba((rgb << 8) | a).into()
}

/// Light/dark dynamic palette matching `Theme.Palette` in `Theme.swift`.
#[derive(Copy, Clone, Debug)]
pub struct Palette {
    pub is_dark: bool,
    pub canopy: Hsla,
    pub canopy_hi: Hsla,
    pub canopy_deep: Hsla,
    pub canopy_soft: Hsla,
    pub sky: Hsla,
    pub hold: Hsla,
    pub hold_deep: Hsla,
    pub cutaway: Hsla,
    pub landed: Hsla,
    pub ink: Hsla,
    pub ink2: Hsla,
    pub ink3: Hsla,
    pub hairline: Hsla,
    pub hairline_strong: Hsla,
    pub surface: Hsla,
    pub surface_sunken: Hsla,
    pub material_tint: Hsla,
    pub stratos: Hsla,
}

impl Palette {
    pub fn for_appearance(appearance: Appearance) -> Self {
        if appearance.is_dark() {
            Self::dark()
        } else {
            Self::light()
        }
    }

    pub fn light() -> Self {
        Self {
            is_dark: false,
            canopy: hex(0xFF6233, 1.0),
            canopy_hi: hex(0xFF8F61, 1.0),
            canopy_deep: hex(0xE34A1C, 1.0),
            canopy_soft: hex(0xFF6233, 0.12),
            sky: hex(0x5E9BFF, 1.0),
            hold: hex(0xF2A600, 1.0),
            hold_deep: hex(0xD48A00, 1.0),
            cutaway: hex(0xE3365A, 1.0),
            landed: hex(0x1FA971, 1.0),
            ink: hex(0x15171C, 1.0),
            ink2: hex(0x5A606C, 1.0),
            ink3: hex(0x8C919C, 1.0),
            hairline: hex(0x15171C, 0.10),
            hairline_strong: hex(0x15171C, 0.16),
            surface: hex(0xFFFFFF, 1.0),
            surface_sunken: hex(0xF2F3F5, 1.0),
            material_tint: hex(0xFFFFFF, 0.88),
            stratos: hex(0x0E1222, 1.0),
        }
    }

    pub fn dark() -> Self {
        Self {
            is_dark: true,
            canopy: hex(0xFF7246, 1.0),
            canopy_hi: hex(0xFF9C73, 1.0),
            canopy_deep: hex(0xF0582B, 1.0),
            canopy_soft: hex(0xFF7246, 0.16),
            sky: hex(0x7EAFFF, 1.0),
            hold: hex(0xFFBB2E, 1.0),
            hold_deep: hex(0xE8A010, 1.0),
            cutaway: hex(0xFF5577, 1.0),
            landed: hex(0x38C98B, 1.0),
            ink: hex(0xF3F4F7, 1.0),
            ink2: hex(0xA4A9B5, 1.0),
            ink3: hex(0x6D7380, 1.0),
            hairline: hex(0xFFFFFF, 0.09),
            hairline_strong: hex(0xFFFFFF, 0.16),
            surface: hex(0x1D1F26, 1.0),
            surface_sunken: hex(0x15171C, 1.0),
            material_tint: hex(0x1E2028, 0.90),
            stratos: hex(0x0E1222, 1.0),
        }
    }

    /// Three-stop gradient colours matching `Theme.Gradient.colors(for:)`.
    pub fn state_gradient_colors(&self, state: BuddyState) -> [Hsla; 3] {
        match state {
            BuddyState::Waiting | BuddyState::Paused => {
                [self.hold.opacity(0.85), self.hold, self.hold_deep]
            }
            BuddyState::Error => [self.cutaway.opacity(0.85), self.cutaway, self.cutaway],
            _ => [self.canopy_hi, self.canopy, self.canopy_deep],
        }
    }

    /// Primary button vertical gradient matching `PrimaryButton` in `Components.swift`.
    pub fn primary_button_gradient(&self, pressed: bool) -> Background {
        linear_gradient(
            180.0,
            linear_color_stop(self.canopy_hi, 0.0),
            linear_color_stop(if pressed { self.canopy_deep } else { self.canopy }, 1.0),
        )
    }

    /// Status dot colour matching `BuddyState.dot`.
    pub fn state_dot(&self, state: BuddyState) -> Hsla {
        match state {
            BuddyState::Waiting | BuddyState::Paused => self.hold,
            BuddyState::Error => self.cutaway,
            BuddyState::Done => self.landed,
            _ => self.canopy,
        }
    }

    /// Soft drop glow colour matching `BuddyView.glow`.
    pub fn state_glow(&self, state: BuddyState) -> (Hsla, f32, f32) {
        match state {
            BuddyState::Waiting | BuddyState::Paused => (self.hold.opacity(0.45), 7.0, 4.0),
            BuddyState::Error => (self.cutaway.opacity(0.40), 6.0, 4.0),
            BuddyState::Working => (self.canopy.opacity(0.55), 10.0, 6.0),
            _ => (self.canopy.opacity(0.40), 6.0, 4.0),
        }
    }

    /// Six-clock colours matching `HistoryView.clockColors`.
    pub fn clock_colors(&self) -> [Hsla; 6] {
        [
            self.ink3,
            self.ink3.opacity(0.5),
            self.canopy,
            self.canopy_hi.opacity(0.6),
            self.sky,
            self.sky.opacity(0.45),
        ]
    }
}

/// Exact macOS `FloatingSurface` shadow stack (`Theme.swift:181-182`).
pub fn floating_shadows(opacity: f32) -> Vec<BoxShadow> {
    vec![
        BoxShadow {
            color: hsla(0.0, 0.0, 0.0, 0.16 * opacity),
            offset: point(px(0.0), px(6.0)),
            blur_radius: px(9.0),
            spread_radius: px(0.0),
            inset: false,
        },
        BoxShadow {
            color: hsla(0.0, 0.0, 0.0, 0.10 * opacity),
            offset: point(px(0.0), px(1.0)),
            blur_radius: px(1.0),
            spread_radius: px(0.0),
            inset: false,
        },
    ]
}

/// Window elevation shadows for floating macOS-style windows (Popover, Settings, History, Onboarding).
pub fn window_shadows() -> Vec<BoxShadow> {
    vec![
        BoxShadow {
            color: hsla(0.0, 0.0, 0.0, 0.24),
            offset: point(px(0.0), px(10.0)),
            blur_radius: px(24.0),
            spread_radius: px(0.0),
            inset: false,
        },
        BoxShadow {
            color: hsla(0.0, 0.0, 0.0, 0.12),
            offset: point(px(0.0), px(2.0)),
            blur_radius: px(4.0),
            spread_radius: px(0.0),
            inset: false,
        },
    ]
}

/// WCAG AA Onboarding palette matching `OnboardingStyle.swift`.
#[derive(Copy, Clone, Debug)]
pub struct ObPalette {
    pub is_dark: bool,
    pub ink: Hsla,
    pub ink2: Hsla,
    pub surface: Hsla,
    pub card: Hsla,
    pub card_on: Hsla,
    pub action: Hsla,
    pub action_text: Hsla,
    pub accent_text: Hsla,
    pub ok: Hsla,
    pub line: Hsla,
    pub hero_ink: Hsla,
}

impl ObPalette {
    pub fn for_appearance(appearance: Appearance) -> Self {
        if appearance.is_dark() {
            Self {
                is_dark: true,
                ink: hex(0xF3F4F7, 1.0),
                ink2: hex(0xB4B9C4, 1.0),
                surface: hex(0x17191F, 1.0),
                card: hex(0x22252D, 1.0),
                card_on: hex(0x3A2620, 1.0),
                action: hex(0xC93C12, 1.0),
                action_text: hex(0xFFFFFF, 1.0),
                accent_text: hex(0xFF9A78, 1.0),
                ok: hex(0x4FD39A, 1.0),
                line: hex(0x3A3E48, 1.0),
                hero_ink: hex(0xFFFFFF, 1.0),
            }
        } else {
            Self {
                is_dark: false,
                ink: hex(0x15171C, 1.0),
                ink2: hex(0x50555F, 1.0),
                surface: hex(0xFFFFFF, 1.0),
                card: hex(0xF6F7F9, 1.0),
                card_on: hex(0xFFF3EE, 1.0),
                action: hex(0xC93C12, 1.0),
                action_text: hex(0xFFFFFF, 1.0),
                accent_text: hex(0xB33A10, 1.0),
                ok: hex(0x137A50, 1.0),
                line: hex(0xD5D8DE, 1.0),
                hero_ink: hex(0x15171C, 1.0),
            }
        }
    }

    pub fn sky_gradient(&self) -> Background {
        if self.is_dark {
            linear_gradient(
                180.0,
                linear_color_stop(hex(0x121A33, 1.0), 0.0),
                linear_color_stop(hex(0x5A3542, 1.0), 1.0),
            )
        } else {
            linear_gradient(
                180.0,
                linear_color_stop(hex(0xA9C6F2, 1.0), 0.0),
                linear_color_stop(hex(0xF6BE9E, 1.0), 1.0),
            )
        }
    }
}

/// What the Drop shows. One mapping from protocol labels, in one place.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BuddyState {
    #[default]
    Idle,
    Listening,
    Thinking,
    Working,
    Waiting,
    Paused,
    Error,
    Done,
}

impl BuddyState {
    pub fn from_label(label: &str) -> Self {
        match label {
            "Listening" => Self::Listening,
            "Thinking" => Self::Thinking,
            "Working" => Self::Working,
            "Paused" => Self::Paused,
            "Waiting for you" => Self::Waiting,
            "Error" => Self::Error,
            "Done" => Self::Done,
            _ => Self::Idle,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Idle => "",
            Self::Listening => "Listening",
            Self::Thinking => "Thinking",
            Self::Working => "Working",
            Self::Waiting => "Waiting for you",
            Self::Paused => "Paused",
            Self::Error => "Error",
            Self::Done => "Done",
        }
    }
}

/// Exact macOS `InputMode` (`Protocol.swift` + `Components.swift`).
#[derive(Copy, Clone, Debug, Eq, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum InputMode {
    DryRun,
    #[default]
    Background,
    Drive,
    Guide,
}

impl InputMode {
    pub const ALL: [Self; 4] = [Self::DryRun, Self::Background, Self::Drive, Self::Guide];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::DryRun => "dry-run",
            Self::Background => "background",
            Self::Drive => "drive",
            Self::Guide => "guide",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::DryRun => "Dry-run",
            Self::Background => "Background",
            Self::Drive => "Drive",
            Self::Guide => "Guide",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Self::DryRun => "Shows what it would do. Nothing is clicked.",
            Self::Background => "Acts in your apps while you keep working. Your pointer stays put.",
            Self::Drive => "Uses your real mouse and keyboard. Move to take over.",
            Self::Guide => "Explains, points and draws. You do the clicking; it never acts.",
        }
    }
}

/// Exact macOS `CaptureMode` (`SettingsView.swift` + `Disclosure.swift`).
#[derive(Copy, Clone, Debug, Eq, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaptureMode {
    #[default]
    Screen,
    App,
}

impl CaptureMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Screen => "screen",
            Self::App => "app",
        }
    }
}

/// Exact macOS `Theme.Buddy.Speed` (`Theme.swift:101`).
#[derive(Copy, Clone, Debug, Eq, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorSpeed {
    Slow,
    #[default]
    Normal,
    Fast,
}

impl CursorSpeed {
    pub const ALL: [Self; 3] = [Self::Slow, Self::Normal, Self::Fast];

    pub fn factor(self) -> f32 {
        match self {
            Self::Slow => 0.65,
            Self::Normal => 1.0,
            Self::Fast => 1.6,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Slow => "Slow",
            Self::Normal => "Normal",
            Self::Fast => "Fast",
        }
    }
}

/// Exact macOS `PointerTolerance` (`SettingsView.swift:146`).
#[derive(Copy, Clone, Debug, Eq, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PointerTolerance {
    Careful,
    #[default]
    Standard,
    Loose,
}

impl PointerTolerance {
    pub const ALL: [Self; 3] = [Self::Careful, Self::Standard, Self::Loose];

    pub fn title(self) -> &'static str {
        match self {
            Self::Careful => "Careful",
            Self::Standard => "Standard",
            Self::Loose => "Loose",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Self::Careful => "Stops on the slightest pointer nudge.",
            Self::Standard => "Stops when you move the pointer deliberately.",
            Self::Loose => "Ignores small accidental bumps on the trackpad.",
        }
    }
}

/// Exact macOS `SpeechSettings.Engine` (`SettingsView.swift:404`).
#[derive(Copy, Clone, Debug, Eq, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpeechEngineKind {
    #[default]
    System,
    Openai,
}

impl SpeechEngineKind {
    pub fn title(self) -> &'static str {
        match self {
            Self::System => "On this computer",
            Self::Openai => "OpenAI (cloud)",
        }
    }
}

/// Typography sizes (pt/px) matching `Theme.Typography`.
pub mod typography {
    pub const DISPLAY: f32 = 26.0;
    pub const TITLE: f32 = 15.0;
    pub const HEADLINE: f32 = 13.0;
    pub const BODY: f32 = 13.0;
    pub const BUBBLE: f32 = 13.5;
    pub const LABEL: f32 = 12.0;
    pub const CALLOUT: f32 = 12.0;
    pub const CAPTION: f32 = 11.0;
    pub const MONO: f32 = 11.0;
}

/// Corner radii matching `Theme.Radius`.
pub mod radius {
    pub const BUBBLE: f32 = 14.0;
    pub const POPOVER: f32 = 14.0;
    pub const WINDOW: f32 = 12.0;
    pub const CARD: f32 = 10.0;
    pub const FIELD: f32 = 8.0;
    pub const BUTTON: f32 = 7.0;
    pub const SEGMENT: f32 = 7.0;
    pub const KEYCAP: f32 = 5.0;
}

/// Spacing scale matching `Theme.Space`.
pub mod space {
    pub const S4: f32 = 4.0;
    pub const S6: f32 = 6.0;
    pub const S8: f32 = 8.0;
    pub const S12: f32 = 12.0;
    pub const S16: f32 = 16.0;
    pub const S20: f32 = 20.0;
    pub const S24: f32 = 24.0;
    pub const S32: f32 = 32.0;
    pub const POPOVER_PADDING: f32 = 14.0;
}

/// Animation timing constants matching `Theme.Duration`.
pub mod duration {
    pub const MICRO_SECS: f32 = 0.12;
    pub const FAST_SECS: f32 = 0.18;
    pub const BASE_SECS: f32 = 0.24;
    pub const SLOW_SECS: f32 = 0.40;
}

/// Companion geometry & flight timing matching `Theme.Buddy`.
pub mod buddy {
    pub const SIZE: f32 = 28.0;
    pub const TIP_X: f32 = 3.0;
    pub const TIP_Y: f32 = 3.0;
    pub const TIP_TO_CENTER_X: f32 = 13.0;
    pub const TIP_TO_CENTER_Y: f32 = 13.0;
    pub const REST_OFFSET_X: f32 = 24.0;
    pub const REST_OFFSET_Y: f32 = 20.0;
    pub const BREATH_PERIOD_SECS: f32 = 3.6;
    pub const TRAIL_SAMPLES: usize = 12;
    pub const TRAIL_STEP_SECS: f32 = 0.022;
    pub const MAX_TILT_DEG: f32 = 40.0;
    pub const PILL_GAP: f32 = 22.0;

    /// Type-on speech bubble character reveal cadence.
    pub const BUBBLE_REVEAL_PER_CHAR_SECS: f32 = 0.022;
    pub const BUBBLE_REVEAL_CAP_SECS: f32 = 0.900;
}
