//! Native Linux System Tray (`StatusNotifierItem` via `ksni`) matching macOS
//! `StatusIcon` + `AppDelegate.statusMenu`, plus a single-instance Unix control
//! socket (`~/.freefall/gpui-ui.sock`) for reopen / compositor shortcut toggles.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::mpsc::Sender;

use ksni::blocking::TrayMethods;
use ksni::{Icon, MenuItem, ToolTip, Tray};

use crate::state::freefall_dot_dir;

#[derive(Clone, Debug)]
pub enum TrayAction {
    TogglePopover,
    OpenPopover,
    ToggleTalk,
    OpenSettings,
    OpenHistory,
    OpenOnboarding,
    StopAll,
    Quit,
}

struct FreefallTray {
    active: bool,
    title: String,
    tooltip: String,
    tx: Sender<TrayAction>,
}

impl Tray for FreefallTray {
    fn id(&self) -> String {
        "ai.freefall.app".to_string()
    }

    fn title(&self) -> String {
        if self.title.is_empty() {
            "Freefall".to_string()
        } else {
            format!("Freefall · {}", self.title)
        }
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        vec![
            render_status_icon(24, self.active),
            render_status_icon(32, self.active),
        ]
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: "Freefall".to_string(),
            description: self.tooltip.clone(),
            ..Default::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        let _ = self.tx.send(TrayAction::TogglePopover);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        use ksni::menu::StandardItem;
        vec![
            StandardItem {
                label: "Open Freefall".to_string(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.send(TrayAction::OpenPopover);
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "History".to_string(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.send(TrayAction::OpenHistory);
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Settings…".to_string(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.send(TrayAction::OpenSettings);
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Quit Freefall".to_string(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.send(TrayAction::Quit);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

pub struct TrayHandle {
    handle: Option<ksni::blocking::Handle<FreefallTray>>,
}

impl TrayHandle {
    pub fn spawn(tx: Sender<TrayAction>) -> Self {
        let tray = FreefallTray {
            active: false,
            title: String::new(),
            tooltip: "Freefall: hold Ctrl+Space to talk. Not sending anything.".to_string(),
            tx,
        };
        let handle = tray.assume_sni_available(true).spawn().ok();
        Self { handle }
    }

    pub fn update(&self, active: bool, title: String, tooltip: String) {
        if let Some(h) = &self.handle {
            let _ = h.update(move |t| {
                t.active = active;
                t.title = title;
                t.tooltip = tooltip;
            });
        }
    }
}

/// Rasterize the exact macOS `StatusIcon` (`main.swift:467`):
/// Drop outline (1.4pt stroke) + optional Canopy orange dot in bottom-right when active.
/// `ksni::Icon` uses big-endian ARGB32 bytes.
fn render_status_icon(size: i32, active: bool) -> Icon {
    let n = size as usize;
    let mut data = vec![0u8; n * n * 4];

    // Map pixel (px, py) to 18×18 macOS coordinate space, where Drop occupies (2..16, 2..16)
    let scale = 18.0 / size as f32;
    let k = 14.0 / 28.0;
    let to_18 = |x: f32, y: f32| (2.0 + x * k, 2.0 + y * k);

    // Precompute Drop outline segments in 18×18 space
    let mut outline = Vec::with_capacity(40);
    outline.push(to_18(3.0, 3.0));
    let cx = 16.0_f32;
    let cy = 16.0_f32;
    let r = 9.0_f32;
    let a0 = (7.34_f32 - cy).atan2(18.43_f32 - cx);
    let mut a1 = (18.43_f32 - cy).atan2(7.34_f32 - cx);
    if a1 < a0 {
        a1 += std::f32::consts::TAU;
    }
    for i in 0..=32 {
        let a = a0 + (a1 - a0) * (i as f32 / 32.0);
        outline.push(to_18(cx + r * a.cos(), cy + r * a.sin()));
    }
    outline.push(to_18(3.0, 3.0));

    let stroke_half = 0.78_f32;

    for y in 0..n {
        for x in 0..n {
            let px = (x as f32 + 0.5) * scale;
            let py = (y as f32 + 0.5) * scale;

            // Distance to Drop stroke polyline
            let mut min_d = f32::MAX;
            for seg in outline.windows(2) {
                let d = dist_to_segment(px, py, seg[0].0, seg[0].1, seg[1].0, seg[1].1);
                if d < min_d {
                    min_d = d;
                }
            }

            let mut out_a = 0.0_f32;
            let mut out_r = 243u8;
            let mut out_g = 244u8;
            let mut out_b = 247u8;

            if min_d < stroke_half + 0.45 {
                let cov = ((stroke_half + 0.45 - min_d) / 0.90).clamp(0.0, 1.0);
                out_a = cov;
            }

            if active {
                // Orange canopy dot at (15, 15) radius 2.2 in 18×18 space
                let dx = px - 14.8;
                let dy = py - 14.8;
                let dd = (dx * dx + dy * dy).sqrt();
                if dd < 2.5 {
                    let cov = ((2.5 - dd) / 0.8).clamp(0.0, 1.0);
                    if cov > 0.05 {
                        out_a = out_a.max(cov);
                        out_r = 255;
                        out_g = 98;
                        out_b = 51;
                    }
                }
            }

            let idx = (y * n + x) * 4;
            data[idx] = (out_a * 255.0).round() as u8;
            data[idx + 1] = out_r;
            data[idx + 2] = out_g;
            data[idx + 3] = out_b;
        }
    }

    Icon {
        width: size,
        height: size,
        data,
    }
}

fn dist_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let dx = bx - ax;
    let dy = by - ay;
    let l2 = dx * dx + dy * dy;
    if l2 <= 1e-6 {
        return ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
    }
    let t = (((px - ax) * dx + (py - ay) * dy) / l2).clamp(0.0, 1.0);
    let proj_x = ax + t * dx;
    let proj_y = ay + t * dy;
    ((px - proj_x).powi(2) + (py - proj_y).powi(2)).sqrt()
}

pub fn control_socket_path() -> PathBuf {
    freefall_dot_dir().join("gpui-ui.sock")
}

/// If another instance is already listening, send it a command and return `true`.
pub fn try_signal_existing(cmd: &str) -> bool {
    let path = control_socket_path();
    if let Ok(mut stream) = UnixStream::connect(&path) {
        let _ = writeln!(stream, "{cmd}");
        return true;
    }
    false
}

/// Start listening on `~/.freefall/gpui-ui.sock` for reopen / compositor keybind commands.
pub fn start_control_socket(tx: Sender<TrayAction>) {
    let dir = freefall_dot_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = control_socket_path();
    let _ = std::fs::remove_file(&path);
    let Ok(listener) = UnixListener::bind(&path) else {
        return;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }

    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            if reader.read_line(&mut line).is_ok() {
                let cmd = line.trim();
                let action = match cmd {
                    "toggle" | "popover" => Some(TrayAction::TogglePopover),
                    "open" => Some(TrayAction::OpenPopover),
                    "talk" => Some(TrayAction::ToggleTalk),
                    "settings" => Some(TrayAction::OpenSettings),
                    "history" => Some(TrayAction::OpenHistory),
                    "onboarding" => Some(TrayAction::OpenOnboarding),
                    "stop" => Some(TrayAction::StopAll),
                    "quit" => Some(TrayAction::Quit),
                    _ => None,
                };
                if let Some(a) = action {
                    let _ = tx.send(a);
                }
            }
        }
    });
}
