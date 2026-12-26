//! Real OS-level pointer & keyboard injection for Linux Wayland (niri).
//!
//! Uses:
//! - `/dev/uinput` (absolute virtual pointer via `python3` stdlib `fcntl`/`struct`,
//!   zero `unsafe` Rust and zero external crates) for `move`, `click`, `double`,
//!   `drag`, and `scroll`.
//! - `wtype` (`zwp_virtual_keyboard_v1`) for UTF-8 pt-BR `type` and `press KEY`.
//! - `xdg-open` / desktop launch for `open "..."`.
//!
//! Safety: callers MUST only execute these actions when the user explicitly
//! selects `drive` mode with `drive_consent == true`.

use std::process::Command;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionCmd {
    Move {
        x: i32,
        y: i32,
    },
    Click {
        x: i32,
        y: i32,
        button: MouseButton,
        count: u8,
    },
    DoubleClick {
        x: i32,
        y: i32,
    },
    Drag {
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
    },
    Scroll {
        x: Option<i32>,
        y: Option<i32>,
        dx: i32,
        dy: i32,
    },
    Type {
        text: String,
    },
    Press {
        key: String,
    },
    Open {
        target: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

impl ActionCmd {
    pub fn describe(&self) -> String {
        match self {
            Self::Move { x, y } => format!("move {x} {y}"),
            Self::Click {
                x,
                y,
                button,
                count,
            } => format!("click {x} {y} {button:?} x{count}"),
            Self::DoubleClick { x, y } => format!("double {x} {y}"),
            Self::Drag { x1, y1, x2, y2 } => format!("drag {x1} {y1} {x2} {y2}"),
            Self::Scroll { x, y, dx, dy } => {
                if let (Some(px), Some(py)) = (x, y) {
                    format!("scroll {px} {py} {dx} {dy}")
                } else {
                    format!("scroll {dx} {dy}")
                }
            }
            Self::Type { text } => {
                format!("type \"{}\"", text.chars().take(24).collect::<String>())
            }
            Self::Press { key } => format!("press {key}"),
            Self::Open { target } => format!("open \"{target}\""),
        }
    }

    /// Scale frame coordinates to display coordinates, returning the target pointer
    /// location (and whether landing should show a click ripple) for Drop flight.
    pub fn scale_coords(&mut self, sx: f32, sy: f32) -> Option<(f32, f32, bool)> {
        match self {
            Self::Move { x, y } => {
                *x = (*x as f32 * sx).round() as i32;
                *y = (*y as f32 * sy).round() as i32;
                Some((*x as f32, *y as f32, false))
            }
            Self::Click { x, y, .. } | Self::DoubleClick { x, y } => {
                *x = (*x as f32 * sx).round() as i32;
                *y = (*y as f32 * sy).round() as i32;
                Some((*x as f32, *y as f32, true))
            }
            Self::Drag { x1, y1, x2, y2 } => {
                *x1 = (*x1 as f32 * sx).round() as i32;
                *y1 = (*y1 as f32 * sy).round() as i32;
                *x2 = (*x2 as f32 * sx).round() as i32;
                *y2 = (*y2 as f32 * sy).round() as i32;
                Some((*x2 as f32, *y2 as f32, true))
            }
            Self::Scroll {
                x: Some(px),
                y: Some(py),
                ..
            } => {
                *px = (*px as f32 * sx).round() as i32;
                *py = (*py as f32 * sy).round() as i32;
                Some((*px as f32, *py as f32, false))
            }
            _ => None,
        }
    }
}

/// Single-pass unquote & unescape matching `src/freefall/commands.py::_unquote`.
pub fn unquote_arg(raw: &str) -> String {
    let t = raw.trim();
    if t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
    {
        let inner = &t[1..t.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '\\'
                && let Some(nxt) = chars.next()
            {
                match nxt {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    '"' => out.push('"'),
                    '\'' => out.push('\''),
                    '\\' => out.push('\\'),
                    other => {
                        out.push('\\');
                        out.push(other);
                    }
                }
                continue;
            }
            out.push(ch);
        }
        out
    } else {
        t.to_string()
    }
}

/// Ordered steps emitted when typing text via `wtype`:
/// - `Text(chunk)`: literal UTF-8 run typed with `wtype -d 8 -- <chunk>`
/// - `Key(keysym)`: explicit XKB keysym (`Return` for `\n`, `Tab` for `\t`) so
///   browsers/apps receive `XKB_KEY_Return` (`0xff0d`) instead of `Linefeed` (`0xff0a`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeStep {
    Text(String),
    Key(&'static str),
}

pub fn build_type_steps(text: &str) -> Vec<TypeStep> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                if !buf.is_empty() {
                    out.push(TypeStep::Text(std::mem::take(&mut buf)));
                }
                out.push(TypeStep::Key("Return"));
            }
            '\n' => {
                if !buf.is_empty() {
                    out.push(TypeStep::Text(std::mem::take(&mut buf)));
                }
                out.push(TypeStep::Key("Return"));
            }
            '\t' => {
                if !buf.is_empty() {
                    out.push(TypeStep::Text(std::mem::take(&mut buf)));
                }
                out.push(TypeStep::Key("Tab"));
            }
            c if c.is_control() => {
                // Skip unsupported ASCII control characters so wtype never fails
            }
            c => buf.push(c),
        }
    }
    if !buf.is_empty() {
        out.push(TypeStep::Text(buf));
    }
    out
}

fn is_element_ref_prefix(rest: &str) -> bool {
    let trimmed = rest.trim_start();
    let Some(after_hash) = trimmed.strip_prefix('#') else {
        return false;
    };
    let digits_len = after_hash.bytes().take_while(|b| b.is_ascii_digit()).count();
    digits_len > 0
        && after_hash[digits_len..]
            .chars()
            .next()
            .is_none_or(|c| c.is_whitespace())
}

/// Parse one action line (`click X Y [left|right|middle] [xN]`, `double X Y`,
/// `move X Y`, `drag X1 Y1 X2 Y2`, `scroll [X Y] DX DY`, `type "text"`,
/// `press KEY[+KEY]`, `open "target"`). Returns `None` for non-action lines.
pub fn parse_action_line(line: &str) -> Option<ActionCmd> {
    let trimmed = line.trim();
    if let Some(rest) = trimmed.strip_prefix("click ") {
        let parts: Vec<&str> = rest.split_whitespace().collect();
        if parts.len() >= 2 {
            let x = parts[0].trim_end_matches(',').parse::<f32>().ok()?.round() as i32;
            let y = parts[1].trim_end_matches(',').parse::<f32>().ok()?.round() as i32;
            let mut button = MouseButton::Left;
            let mut count = 1u8;
            for tok in &parts[2..] {
                let lower = tok.to_ascii_lowercase();
                match lower.as_str() {
                    "left" => button = MouseButton::Left,
                    "right" => button = MouseButton::Right,
                    "middle" => button = MouseButton::Middle,
                    s if s.starts_with('x') => {
                        if let Ok(n) = s[1..].parse::<u8>() {
                            count = n.clamp(1, 5);
                        }
                    }
                    _ => {}
                }
            }
            return Some(ActionCmd::Click {
                x,
                y,
                button,
                count,
            });
        }
    }
    if let Some(rest) = trimmed
        .strip_prefix("right ")
        .or_else(|| trimmed.strip_prefix("right_click "))
    {
        let parts: Vec<&str> = rest.split_whitespace().collect();
        if parts.len() >= 2 {
            let x = parts[0].trim_end_matches(',').parse::<f32>().ok()?.round() as i32;
            let y = parts[1].trim_end_matches(',').parse::<f32>().ok()?.round() as i32;
            return Some(ActionCmd::Click {
                x,
                y,
                button: MouseButton::Right,
                count: 1,
            });
        }
    }
    if let Some(rest) = trimmed.strip_prefix("double ") {
        let parts: Vec<&str> = rest.split_whitespace().collect();
        if parts.len() >= 2 {
            let x = parts[0].trim_end_matches(',').parse::<f32>().ok()?.round() as i32;
            let y = parts[1].trim_end_matches(',').parse::<f32>().ok()?.round() as i32;
            return Some(ActionCmd::DoubleClick { x, y });
        }
    }
    if let Some(rest) = trimmed.strip_prefix("move ") {
        let parts: Vec<&str> = rest.split_whitespace().collect();
        if parts.len() >= 2 {
            let x = parts[0].trim_end_matches(',').parse::<f32>().ok()?.round() as i32;
            let y = parts[1].trim_end_matches(',').parse::<f32>().ok()?.round() as i32;
            return Some(ActionCmd::Move { x, y });
        }
    }
    if let Some(rest) = trimmed.strip_prefix("drag ") {
        let parts: Vec<&str> = rest.split_whitespace().collect();
        if parts.len() >= 4 {
            let x1 = parts[0].trim_end_matches(',').parse::<f32>().ok()?.round() as i32;
            let y1 = parts[1].trim_end_matches(',').parse::<f32>().ok()?.round() as i32;
            let x2 = parts[2].trim_end_matches(',').parse::<f32>().ok()?.round() as i32;
            let y2 = parts[3].trim_end_matches(',').parse::<f32>().ok()?.round() as i32;
            return Some(ActionCmd::Drag { x1, y1, x2, y2 });
        }
    }
    if let Some(rest) = trimmed.strip_prefix("scroll ") {
        let nums: Vec<i32> = rest
            .split_whitespace()
            .filter_map(|p| p.trim_end_matches(',').parse::<f32>().ok().map(|v| v.round() as i32))
            .collect();
        match nums.as_slice() {
            [x, y, dx, dy] => {
                return Some(ActionCmd::Scroll {
                    x: Some(*x),
                    y: Some(*y),
                    dx: *dx,
                    dy: *dy,
                });
            }
            [dx, dy] => {
                return Some(ActionCmd::Scroll {
                    x: None,
                    y: None,
                    dx: *dx,
                    dy: *dy,
                });
            }
            [dy] => {
                return Some(ActionCmd::Scroll {
                    x: None,
                    y: None,
                    dx: 0,
                    dy: *dy,
                });
            }
            _ => {}
        }
    }
    if let Some(rest) = trimmed.strip_prefix("type ") {
        if !is_element_ref_prefix(rest) {
            let text = unquote_arg(rest);
            if !text.is_empty() {
                return Some(ActionCmd::Type { text });
            }
        }
    }
    if let Some(rest) = trimmed.strip_prefix("press ") {
        let key = rest.trim().to_string();
        if !key.is_empty() && !is_element_ref_prefix(&key) {
            return Some(ActionCmd::Press { key });
        }
    }
    if let Some(rest) = trimmed.strip_prefix("open ") {
        let target = unquote_arg(rest);
        if !target.is_empty() {
            return Some(ActionCmd::Open { target });
        }
    }
    None
}

/// Execute a sequence of actions on the real desktop via `/dev/uinput`, `wtype`, and `xdg-open`.
pub fn execute_actions(actions: &[ActionCmd], screen_w: i32, screen_h: i32) -> Result<usize, String> {
    let mut executed = 0usize;
    let sw = screen_w.max(1);
    let sh = screen_h.max(1);

    for action in actions {
        match action {
            ActionCmd::Type { text } => {
                execute_type_text(text)?;
            }
            ActionCmd::Press { key } => {
                execute_key_combo(key)?;
            }
            ActionCmd::Move { x, y } => {
                run_uinput_pointer("move", *x, *y, 0, 0, 0, 1, sw, sh)?;
            }
            ActionCmd::Click {
                x,
                y,
                button,
                count,
            } => {
                let btn = match button {
                    MouseButton::Left => 0x110,   // BTN_LEFT
                    MouseButton::Right => 0x111,  // BTN_RIGHT
                    MouseButton::Middle => 0x112, // BTN_MIDDLE
                };
                run_uinput_pointer("click", *x, *y, 0, 0, btn, *count as i32, sw, sh)?;
            }
            ActionCmd::DoubleClick { x, y } => {
                run_uinput_pointer("click", *x, *y, 0, 0, 0x110, 2, sw, sh)?;
            }
            ActionCmd::Drag { x1, y1, x2, y2 } => {
                run_uinput_pointer("drag", *x1, *y1, *x2, *y2, 0x110, 1, sw, sh)?;
            }
            ActionCmd::Scroll { x, y, dx, dy } => {
                let (px, py) = (x.unwrap_or(-1), y.unwrap_or(-1));
                run_uinput_pointer("scroll", px, py, *dx, *dy, 0, 1, sw, sh)?;
            }
            ActionCmd::Open { target } => {
                execute_open(target)?;
            }
        }
        executed += 1;
    }
    Ok(executed)
}

fn execute_open(target: &str) -> Result<(), String> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return Err("empty open target".to_string());
    }
    // URL or existing file/folder path -> xdg-open
    let expanded = if let Some(rest) = trimmed.strip_prefix("~/") {
        std::env::var("HOME")
            .map(|h| format!("{h}/{rest}"))
            .unwrap_or_else(|_| trimmed.to_string())
    } else {
        trimmed.to_string()
    };
    if expanded.starts_with("http://")
        || expanded.starts_with("https://")
        || expanded.starts_with("mailto:")
        || std::path::Path::new(&expanded).exists()
    {
        Command::new("xdg-open")
            .arg(&expanded)
            .spawn()
            .map_err(|e| format!("xdg-open failed: {e}"))?;
        return Ok(());
    }
    // Try launching desktop app via gtk-launch or lowercase binary name
    let bin = trimmed.to_ascii_lowercase().replace(' ', "-");
    if Command::new(&bin).spawn().is_ok() {
        return Ok(());
    }
    if Command::new("gtk-launch").arg(&bin).spawn().is_ok() {
        return Ok(());
    }
    Command::new("xdg-open")
        .arg(trimmed)
        .spawn()
        .map_err(|e| format!("open failed for {trimmed}: {e}"))?;
    Ok(())
}

fn resolve_wtype_bin() -> std::path::PathBuf {
    for candidate in ["/usr/bin/wtype", "/usr/local/bin/wtype"] {
        let p = std::path::PathBuf::from(candidate);
        if p.exists() {
            return p;
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let p = std::path::PathBuf::from(home).join(".local/bin/wtype");
        if p.exists() {
            return p;
        }
    }
    std::path::PathBuf::from("wtype")
}

fn run_wtype_checked(args: &[&str], label: &str) -> Result<(), String> {
    let bin = resolve_wtype_bin();
    let out = Command::new(&bin)
        .args(args)
        .output()
        .map_err(|e| format!("wtype ({label}) failed to launch {}: {e}", bin.display()))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("wtype ({label}) exited with {}", out.status)
        } else {
            format!("wtype ({label}) failed: {stderr}")
        });
    }
    Ok(())
}

fn execute_type_text(text: &str) -> Result<(), String> {
    let steps = build_type_steps(text);
    for (idx, step) in steps.iter().enumerate() {
        match step {
            TypeStep::Text(chunk) => {
                // 8 ms inter-keystroke delay keeps Wayland/niri + Chromium/Electron from
                // dropping keystrokes when the virtual keyboard destroys on exit.
                run_wtype_checked(&["-d", "8", "--", chunk.as_str()], "type")?;
            }
            TypeStep::Key(keysym) => {
                if idx > 0 {
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
                run_wtype_checked(&["-k", keysym], keysym)?;
            }
        }
    }
    Ok(())
}

/// Map a Freefall modifier name to `wtype -M/-m` modifier token.
fn map_wtype_modifier(mod_name: &str) -> Option<&'static str> {
    match mod_name.trim().to_ascii_lowercase().as_str() {
        "ctrl" | "control" | "ctl" | "rightcontrol" | "rightctrl" => Some("ctrl"),
        "alt" | "option" | "opt" | "rightoption" | "rightalt" => Some("alt"),
        "altgr" => Some("altgr"),
        "shift" | "rightshift" => Some("shift"),
        "super" | "meta" | "cmd" | "command" | "win" | "rightcmd" | "rightwin" => Some("logo"),
        "capslock" | "caps_lock" => Some("capslock"),
        _ => None,
    }
}

/// Map any Freefall canonical key name (`src/freefall/act/keys.py`) to an exact
/// case-sensitive `libxkbcommon` keysym name accepted by `wtype -k`.
pub fn map_xkb_key(key: &str) -> String {
    let trimmed = key.trim();
    let lower = trimmed.to_ascii_lowercase();
    match lower.as_str() {
        "enter" | "return" | "ret" => "Return".to_string(),
        "kp_enter" => "KP_Enter".to_string(),
        "esc" | "escape" => "Escape".to_string(),
        "tab" => "Tab".to_string(),
        "backtab" => "ISO_Left_Tab".to_string(),
        // In Freefall's protocol `delete` is BackSpace and `del`/`forwarddelete` is Forward Delete.
        "backspace" | "bksp" | "delete" => "BackSpace".to_string(),
        "del" | "forwarddelete" => "Delete".to_string(),
        "space" | "spacebar" => "space".to_string(),
        "up" | "arrowup" | "arrow_up" | "up_arrow" => "Up".to_string(),
        "down" | "arrowdown" | "arrow_down" | "down_arrow" => "Down".to_string(),
        "left" | "arrowleft" | "arrow_left" | "left_arrow" => "Left".to_string(),
        "right" | "arrowright" | "arrow_right" | "right_arrow" => "Right".to_string(),
        "home" => "Home".to_string(),
        "end" => "End".to_string(),
        "pageup" | "page_up" | "pgup" => "Prior".to_string(),
        "pagedown" | "page_down" | "pgdn" => "Next".to_string(),
        "insert" | "ins" => "Insert".to_string(),
        "help" => "Help".to_string(),
        "capslock" | "caps_lock" => "Caps_Lock".to_string(),
        "print" | "printscreen" => "Print".to_string(),
        "menu" => "Menu".to_string(),
        "volumeup" => "XF86AudioRaiseVolume".to_string(),
        "volumedown" => "XF86AudioLowerVolume".to_string(),
        "mute" => "XF86AudioMute".to_string(),
        // Standalone modifier key taps (`press win`, `press shift`, etc.)
        "win" | "super" | "cmd" | "command" | "meta" => "Super_L".to_string(),
        "rightwin" | "rightcmd" => "Super_R".to_string(),
        "ctrl" | "control" | "ctl" => "Control_L".to_string(),
        "rightctrl" | "rightcontrol" => "Control_R".to_string(),
        "alt" | "option" | "opt" => "Alt_L".to_string(),
        "rightalt" | "rightoption" => "Alt_R".to_string(),
        "shift" => "Shift_L".to_string(),
        "rightshift" => "Shift_R".to_string(),
        // Function keys (`xkb_keysym_from_name` is case-sensitive: F1..F24, not f1..f24)
        "f1" => "F1".to_string(),
        "f2" => "F2".to_string(),
        "f3" => "F3".to_string(),
        "f4" => "F4".to_string(),
        "f5" => "F5".to_string(),
        "f6" => "F6".to_string(),
        "f7" => "F7".to_string(),
        "f8" => "F8".to_string(),
        "f9" => "F9".to_string(),
        "f10" => "F10".to_string(),
        "f11" => "F11".to_string(),
        "f12" => "F12".to_string(),
        // ASCII punctuation (`xkb_keysym_from_name` requires named keysyms, not literal symbols)
        "-" | "minus" => "minus".to_string(),
        "=" | "equal" | "equals" => "equal".to_string(),
        "+" | "plus" => "plus".to_string(),
        "/" | "slash" => "slash".to_string(),
        "\\" | "backslash" => "backslash".to_string(),
        "." | "period" => "period".to_string(),
        "," | "comma" => "comma".to_string(),
        ";" | "semicolon" => "semicolon".to_string(),
        "'" | "quote" | "apostrophe" => "apostrophe".to_string(),
        "[" | "bracketleft" => "bracketleft".to_string(),
        "]" | "bracketright" => "bracketright".to_string(),
        "`" | "grave" | "backtick" => "grave".to_string(),
        "?" | "question" => "question".to_string(),
        ":" | "colon" => "colon".to_string(),
        "@" | "at" => "at".to_string(),
        "#" | "numbersign" => "numbersign".to_string(),
        "$" | "dollar" => "dollar".to_string(),
        "%" | "percent" => "percent".to_string(),
        "^" | "asciicircum" => "asciicircum".to_string(),
        "&" | "ampersand" => "ampersand".to_string(),
        "*" | "asterisk" => "asterisk".to_string(),
        "(" | "parenleft" => "parenleft".to_string(),
        ")" | "parenright" => "parenright".to_string(),
        "_" | "underscore" => "underscore".to_string(),
        "{" | "braceleft" => "braceleft".to_string(),
        "}" | "braceright" => "braceright".to_string(),
        "|" | "bar" => "bar".to_string(),
        "~" | "asciitilde" => "asciitilde".to_string(),
        "!" | "exclam" => "exclam".to_string(),
        "<" | "less" => "less".to_string(),
        ">" | "greater" => "greater".to_string(),
        "\"" | "quotedbl" => "quotedbl".to_string(),
        _ => trimmed.to_string(),
    }
}

/// Split a key combo like `ctrl+shift+t`, `ctrl++`, or `win` into `(wtype_modifiers, xkb_key)`.
pub fn parse_key_combo(combo: &str) -> Option<(Vec<&'static str>, String)> {
    let trimmed = combo.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed == "+" {
        return Some((Vec::new(), "plus".to_string()));
    }
    // Preserve trailing literal `+` in combos such as `ctrl++` or `ctrl+shift++`.
    let (prefix, trailing_plus) = if let Some(p) = trimmed.strip_suffix("++") {
        (p, true)
    } else {
        (trimmed, false)
    };
    let mut parts: Vec<&str> = prefix
        .split('+')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if trailing_plus {
        parts.push("+");
    }
    if parts.is_empty() {
        return None;
    }
    let key = map_xkb_key(parts[parts.len() - 1]);
    let mods = parts[..parts.len() - 1]
        .iter()
        .filter_map(|m| map_wtype_modifier(m))
        .collect();
    Some((mods, key))
}

fn execute_key_combo(combo: &str) -> Result<(), String> {
    let Some((mods, mapped_key)) = parse_key_combo(combo) else {
        return Ok(());
    };
    let mut args: Vec<String> = Vec::new();
    for m in &mods {
        args.push("-M".to_string());
        args.push((*m).to_string());
    }
    args.push("-k".to_string());
    args.push(mapped_key);
    for m in mods.iter().rev() {
        args.push("-m".to_string());
        args.push((*m).to_string());
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    run_wtype_checked(&refs, combo)
}

#[allow(clippy::too_many_arguments)]
fn run_uinput_pointer(
    op: &str,
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
    btn: i32,
    count: i32,
    screen_w: i32,
    screen_h: i32,
) -> Result<(), String> {
    let script = r#"
import fcntl, os, struct, sys, time

op = sys.argv[1]
x1, y1, x2, y2, btn, count, sw, sh = [int(a) for a in sys.argv[2:10]]

UI_SET_EVBIT = 0x40045564
UI_SET_KEYBIT = 0x40045565
UI_SET_RELBIT = 0x40045566
UI_SET_ABSBIT = 0x40045567
UI_DEV_CREATE = 0x5501
UI_DEV_DESTROY = 0x5502
UI_ABS_SETUP = 0x401c5504
UI_DEV_SETUP = 0x405c5503

EV_SYN, EV_KEY, EV_REL, EV_ABS = 0x00, 0x01, 0x02, 0x03
SYN_REPORT = 0
ABS_X, ABS_Y = 0x00, 0x01
REL_HWHEEL, REL_WHEEL = 0x06, 0x08

fd = os.open("/dev/uinput", os.O_WRONLY | os.O_NONBLOCK)
try:
    fcntl.ioctl(fd, UI_SET_EVBIT, EV_KEY)
    for b in (0x110, 0x111, 0x112):
        fcntl.ioctl(fd, UI_SET_KEYBIT, b)
    fcntl.ioctl(fd, UI_SET_EVBIT, EV_ABS)
    fcntl.ioctl(fd, UI_SET_ABSBIT, ABS_X)
    fcntl.ioctl(fd, UI_SET_ABSBIT, ABS_Y)
    fcntl.ioctl(fd, UI_SET_EVBIT, EV_REL)
    fcntl.ioctl(fd, UI_SET_RELBIT, REL_WHEEL)
    fcntl.ioctl(fd, UI_SET_RELBIT, REL_HWHEEL)

    fcntl.ioctl(fd, UI_ABS_SETUP, struct.pack("Hxxiiiiii", ABS_X, 0, 0, max(1, sw - 1), 0, 0, 0))
    fcntl.ioctl(fd, UI_ABS_SETUP, struct.pack("Hxxiiiiii", ABS_Y, 0, 0, max(1, sh - 1), 0, 0, 0))

    name = b"freefall-virtual-pointer".ljust(80, b"\0")
    fcntl.ioctl(fd, UI_DEV_SETUP, struct.pack("HHHH80sI", 0x03, 0x1234, 0x5678, 1, name, 0))
    fcntl.ioctl(fd, UI_DEV_CREATE)
    time.sleep(0.08)

    def emit(t, c, v):
        os.write(fd, struct.pack("llHHi", 0, 0, t, c, v))
    def syn():
        emit(EV_SYN, SYN_REPORT, 0)
    def move_abs(px, py):
        emit(EV_ABS, ABS_X, max(0, min(sw - 1, px)))
        emit(EV_ABS, ABS_Y, max(0, min(sh - 1, py)))
        syn()

    if op in ("move", "click"):
        move_abs(x1, y1)
        time.sleep(0.03)
    if op == "click":
        for i in range(max(1, count)):
            emit(EV_KEY, btn, 1); syn(); time.sleep(0.025)
            emit(EV_KEY, btn, 0); syn()
            if i + 1 < count:
                time.sleep(0.06)
    elif op == "drag":
        move_abs(x1, y1)
        time.sleep(0.03)
        emit(EV_KEY, btn, 1); syn(); time.sleep(0.04)
        steps = 12
        for s in range(1, steps + 1):
            t = s / steps
            move_abs(round(x1 + (x2 - x1) * t), round(y1 + (y2 - y1) * t))
            time.sleep(0.015)
        emit(EV_KEY, btn, 0); syn()
    elif op == "scroll":
        if x1 >= 0 and y1 >= 0:
            move_abs(x1, y1)
            time.sleep(0.02)
        if y2 != 0:
            emit(EV_REL, REL_WHEEL, y2); syn()
        if x2 != 0:
            emit(EV_REL, REL_HWHEEL, x2); syn()
    time.sleep(0.03)
    fcntl.ioctl(fd, UI_DEV_DESTROY)
finally:
    os.close(fd)
"#;
    let out = Command::new("python3")
        .arg("-c")
        .arg(script)
        .args([
            op,
            &x1.to_string(),
            &y1.to_string(),
            &x2.to_string(),
            &y2.to_string(),
            &btn.to_string(),
            &count.to_string(),
            &screen_w.to_string(),
            &screen_h.to_string(),
        ])
        .output()
        .map_err(|e| format!("uinput spawn failed: {e}"))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            format!("uinput failed ({})", out.status)
        } else {
            err
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_drive_action_commands() {
        assert_eq!(
            parse_action_line("click 420 310"),
            Some(ActionCmd::Click {
                x: 420,
                y: 310,
                button: MouseButton::Left,
                count: 1
            })
        );
        assert_eq!(
            parse_action_line("click 420 310 right x2"),
            Some(ActionCmd::Click {
                x: 420,
                y: 310,
                button: MouseButton::Right,
                count: 2
            })
        );
        assert_eq!(
            parse_action_line("double 100 200"),
            Some(ActionCmd::DoubleClick { x: 100, y: 200 })
        );
        assert_eq!(
            parse_action_line("move 50 60"),
            Some(ActionCmd::Move { x: 50, y: 60 })
        );
        assert_eq!(
            parse_action_line("drag 10 20 300 400"),
            Some(ActionCmd::Drag {
                x1: 10,
                y1: 20,
                x2: 300,
                y2: 400
            })
        );
        assert_eq!(
            parse_action_line("scroll 640 360 0 -5"),
            Some(ActionCmd::Scroll {
                x: Some(640),
                y: Some(360),
                dx: 0,
                dy: -5
            })
        );
        assert_eq!(
            parse_action_line("type \"olá mundo\\n\""),
            Some(ActionCmd::Type {
                text: "olá mundo\n".to_string()
            })
        );
        assert_eq!(
            parse_action_line("press ctrl+l"),
            Some(ActionCmd::Press {
                key: "ctrl+l".to_string()
            })
        );
        assert_eq!(
            parse_action_line("open \"https://opencode.ai\""),
            Some(ActionCmd::Open {
                target: "https://opencode.ai".to_string()
            })
        );
    }

    #[test]
    fn scale_coords_maps_1280x720_to_1920x1080() {
        let mut click = parse_action_line("click 640 360").unwrap();
        let fly = click.scale_coords(1.5, 1.5);
        assert_eq!(fly, Some((960.0, 540.0, true)));
        assert_eq!(
            click,
            ActionCmd::Click {
                x: 960,
                y: 540,
                button: MouseButton::Left,
                count: 1
            }
        );

        let mut drag = parse_action_line("drag 100 200 400 500").unwrap();
        let fly_drag = drag.scale_coords(1.5, 1.5);
        assert_eq!(fly_drag, Some((600.0, 750.0, true)));
        assert_eq!(
            drag,
            ActionCmd::Drag {
                x1: 150,
                y1: 300,
                x2: 600,
                y2: 750
            }
        );
    }

    #[test]
    fn type_steps_split_newlines_and_tabs_into_real_return_and_tab_keys() {
        assert_eq!(
            build_type_steps("mail.google.com\n"),
            vec![
                TypeStep::Text("mail.google.com".into()),
                TypeStep::Key("Return"),
            ]
        );
        assert_eq!(
            build_type_steps("olá ação\r\nlinha 2\tcol"),
            vec![
                TypeStep::Text("olá ação".into()),
                TypeStep::Key("Return"),
                TypeStep::Text("linha 2".into()),
                TypeStep::Key("Tab"),
                TypeStep::Text("col".into()),
            ]
        );
        assert_eq!(
            build_type_steps("\n"),
            vec![TypeStep::Key("Return")]
        );
    }

    #[test]
    fn unquote_arg_handles_escaped_backslashes_and_ignores_element_refs() {
        // Escaped backslash before `n` must stay literal `\n`, not newline.
        assert_eq!(unquote_arg("\"C:\\\\new\\\\file\""), "C:\\new\\file");
        assert_eq!(unquote_arg("\"https://mail.google.com\\n\""), "https://mail.google.com\n");
        // Element-addressed commands must not type literal `#3 "foo"`.
        assert_eq!(parse_action_line("type #3 \"hello\""), None);
        assert_eq!(parse_action_line("press #3"), None);
        // Hash text that is NOT an element ref still works.
        assert_eq!(
            parse_action_line("type \"#hashtag\""),
            Some(ActionCmd::Type {
                text: "#hashtag".into()
            })
        );
    }

    #[test]
    fn key_combos_map_case_sensitive_xkb_names_and_punctuation() {
        assert_eq!(parse_key_combo("f5"), Some((vec![], "F5".into())));
        assert_eq!(parse_key_combo("del"), Some((vec![], "Delete".into())));
        assert_eq!(parse_key_combo("delete"), Some((vec![], "BackSpace".into())));
        assert_eq!(parse_key_combo("backspace"), Some((vec![], "BackSpace".into())));
        assert_eq!(parse_key_combo("win"), Some((vec![], "Super_L".into())));
        assert_eq!(parse_key_combo("ctrl+l"), Some((vec!["ctrl"], "l".into())));
        assert_eq!(parse_key_combo("ctrl++"), Some((vec!["ctrl"], "plus".into())));
        assert_eq!(parse_key_combo("ctrl+-"), Some((vec!["ctrl"], "minus".into())));
        assert_eq!(parse_key_combo("ctrl+/"), Some((vec!["ctrl"], "slash".into())));
        assert_eq!(parse_key_combo("ctrl+shift+t"), Some((vec!["ctrl", "shift"], "t".into())));
        assert_eq!(parse_key_combo("return"), Some((vec![], "Return".into())));
    }
}
