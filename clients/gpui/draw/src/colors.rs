//! Color definitions and parsing for Freefall `x-draw` overlays.

/// An 8-bit RGBA color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

/// Default Freefall canopy accent color (`#FF6233`).
pub const CANOPY_ACCENT: Rgba = Rgba::rgb(0xFF, 0x62, 0x33);

impl Rgba {
    /// Creates an opaque RGB color (`a = 255`).
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Creates an RGBA color.
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Returns a copy with the specified alpha byte.
    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    /// Converts the color to normalized `[f32; 4]` components in `0.0..=1.0`.
    pub fn to_f32_array(self) -> [f32; 4] {
        [
            self.r as f32 / 255.0,
            self.g as f32 / 255.0,
            self.b as f32 / 255.0,
            self.a as f32 / 255.0,
        ]
    }

    /// Formats as `#RRGGBB` when opaque, or `#RRGGBBAA` when translucent.
    pub fn to_hex(self) -> String {
        if self.a == 255 {
            format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
        } else {
            format!("#{:02X}{:02X}{:02X}{:02X}", self.r, self.g, self.b, self.a)
        }
    }
}

impl Default for Rgba {
    fn default() -> Self {
        CANOPY_ACCENT
    }
}

/// All named colors accepted by `x-draw` (case-insensitive).
pub fn named_color(name: &str) -> Option<Rgba> {
    let lower = name.to_ascii_lowercase();
    match lower.as_str() {
        "red" => Some(Rgba::rgb(0xFF, 0x3B, 0x30)),
        "orange" => Some(Rgba::rgb(0xFF, 0x95, 0x00)),
        "yellow" => Some(Rgba::rgb(0xFF, 0xCC, 0x00)),
        "green" => Some(Rgba::rgb(0x34, 0xC7, 0x59)),
        "mint" => Some(Rgba::rgb(0x00, 0xC7, 0xBE)),
        "teal" => Some(Rgba::rgb(0x30, 0xB0, 0xC7)),
        "cyan" => Some(Rgba::rgb(0x32, 0xAD, 0xE6)),
        "blue" => Some(Rgba::rgb(0x00, 0x7A, 0xFF)),
        "indigo" => Some(Rgba::rgb(0x58, 0x56, 0xD6)),
        "purple" => Some(Rgba::rgb(0xAF, 0x52, 0xDE)),
        "pink" => Some(Rgba::rgb(0xFF, 0x2D, 0x55)),
        "brown" => Some(Rgba::rgb(0xA2, 0x84, 0x5E)),
        "gray" => Some(Rgba::rgb(0x8E, 0x8E, 0x93)),
        "white" => Some(Rgba::rgb(0xFF, 0xFF, 0xFF)),
        "black" => Some(Rgba::rgb(0x00, 0x00, 0x00)),
        _ => None,
    }
}

/// Parses `#RRGGBB` or `#RRGGBBAA` hex color strings.
pub fn parse_hex_color(input: &str) -> Option<Rgba> {
    let hex = input.strip_prefix('#')?;
    match hex.len() {
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some(Rgba::rgb(r, g, b))
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some(Rgba::rgba(r, g, b, a))
        }
        _ => None,
    }
}

/// Parses either a `#RRGGBB`/`#RRGGBBAA` hex string or a named `x-draw` color.
pub fn parse_color(input: &str) -> Option<Rgba> {
    if input.starts_with('#') {
        parse_hex_color(input)
    } else {
        named_color(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canopy_accent_is_ff6233() {
        assert_eq!(CANOPY_ACCENT, Rgba::rgb(0xFF, 0x62, 0x33));
        assert_eq!(CANOPY_ACCENT.to_hex(), "#FF6233");
        assert_eq!(Rgba::default(), CANOPY_ACCENT);
    }

    #[test]
    fn all_named_colors_parse_case_insensitively() {
        let names = [
            "red", "orange", "yellow", "green", "mint", "teal", "cyan", "blue", "indigo", "purple",
            "pink", "brown", "gray", "white", "black",
        ];
        for name in names {
            assert!(named_color(name).is_some(), "missing color {name}");
            assert_eq!(named_color(name), parse_color(&name.to_ascii_uppercase()));
        }
        assert!(named_color("magenta").is_none());
        assert!(named_color("grey").is_none());
    }

    #[test]
    fn hex_colors_rrggbb_and_rrggbbaa() {
        assert_eq!(parse_color("#ff6233"), Some(CANOPY_ACCENT));
        assert_eq!(parse_color("#007AFF80"), Some(Rgba::rgba(0x00, 0x7A, 0xFF, 0x80)));
        assert_eq!(Rgba::rgba(0x00, 0x7A, 0xFF, 0x80).to_hex(), "#007AFF80");
        assert!(parse_hex_color("#fff").is_none());
        assert!(parse_hex_color("ff6233").is_none());
        assert!(parse_hex_color("#GGGGGG").is_none());
    }

    #[test]
    fn alpha_and_f32_conversion() {
        let c = Rgba::rgb(255, 0, 128).with_alpha(0);
        assert_eq!(c.a, 0);
        let arr = Rgba::rgba(255, 0, 0, 255).to_f32_array();
        assert_eq!(arr, [1.0, 0.0, 0.0, 1.0]);
    }
}
