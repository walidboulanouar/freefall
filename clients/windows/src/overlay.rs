//! The drawing layer on Windows (`x-draw`, the `draw` capability).
//!
//! One top-level window, `WS_POPUP` with `WS_EX_LAYERED | WS_EX_TRANSPARENT |
//! WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`: on top, never
//! activated or focused, every click goes through it. It is left out of every
//! capture with `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`, so the
//! model never sees its own marks (the client never sends `draw.visible`).
//! Without that (Windows before 10 2004) there is no layer and no `draw`.
//!
//! Cheap by design: the window is created on the first drawing and destroyed
//! when the last one goes; it is sized to the drawings' bounding box, not the
//! monitor; it repaints only when the drawing list changes (no timer, no
//! animation); its UI thread sleeps in `GetMessage` between changes. Painting
//! is plain software into a premultiplied 32-bpp DIB, shown with
//! `UpdateLayeredWindow`; text is GDI (Segoe UI Variable, grayscale
//! antialiasing) drawn into a mask. No Direct2D, no D3D device.
//!
//! Coordinates are global points, physical pixels on Windows (the process is
//! per-monitor DPI aware v2): the session maps frame pixels with the same
//! `Mapping` it maps clicks with, and text and strokes scale with the
//! monitor's DPI. The layout (what goes where) is the core's
//! (`freefall_client_core::draw::layout`), the same boxes the password-field
//! check used. Everything above the `os` module is OS-neutral and tested on
//! any OS.

use freefall_client_core::draw::{self, Align, LABEL_PX, PAD_X, PAD_Y, Part, Rgba, TextStyle};

/// Premultiplied BGRA pixels of one paint, top-down, at global `x0, y0`.
#[derive(Debug, Clone, PartialEq)]
pub struct Canvas {
    pub x0: i32,
    pub y0: i32,
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

fn clamp01(v: f64) -> f64 {
    v.clamp(0.0, 1.0)
}

fn seg_dist(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ((p.0 - a.0 - t * dx).powi(2) + (p.1 - a.1 - t * dy).powi(2)).sqrt()
}

/// Signed distance to a rounded rect (negative inside).
fn sd_round_rect(p: (f64, f64), r: [f64; 4], radius: f64) -> f64 {
    let (hx, hy) = (r[2] / 2.0, r[3] / 2.0);
    let rad = radius.min(hx).min(hy).max(0.0);
    let qx = (p.0 - (r[0] + hx)).abs() - (hx - rad);
    let qy = (p.1 - (r[1] + hy)).abs() - (hy - rad);
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - rad
}

/// Signed distance to an ellipse (exact for circles, close otherwise).
fn sd_ellipse(p: (f64, f64), r: [f64; 4]) -> f64 {
    let (a, b) = ((r[2] / 2.0).max(0.01), (r[3] / 2.0).max(0.01));
    let (dx, dy) = (p.0 - (r[0] + a), p.1 - (r[1] + b));
    if (a - b).abs() < 0.5 {
        return (dx * dx + dy * dy).sqrt() - a;
    }
    let k0 = ((dx / a).powi(2) + (dy / b).powi(2)).sqrt();
    let k1 = ((dx / (a * a)).powi(2) + (dy / (b * b)).powi(2)).sqrt();
    if k1 == 0.0 { -a.min(b) } else { k0 * (k0 - 1.0) / k1 }
}

impl Canvas {
    /// A transparent canvas over `bbox` (`[x, y, w, h]`, global pixels).
    pub fn new(bbox: [i32; 4]) -> Canvas {
        let (w, h) = (bbox[2].max(1) as u32, bbox[3].max(1) as u32);
        Canvas {
            x0: bbox[0],
            y0: bbox[1],
            w,
            h,
            px: vec![0; w as usize * h as usize * 4],
        }
    }

    /// The pixel columns and rows a global box touches, clipped to the canvas.
    fn span(&self, r: [f64; 4]) -> Option<(u32, u32, u32, u32)> {
        let x1 = ((r[0].floor() as i64 - self.x0 as i64).max(0)) as u32;
        let y1 = ((r[1].floor() as i64 - self.y0 as i64).max(0)) as u32;
        let x2 = (((r[0] + r[2]).ceil() as i64 - self.x0 as i64).min(self.w as i64)).max(0) as u32;
        let y2 = (((r[1] + r[3]).ceil() as i64 - self.y0 as i64).min(self.h as i64)).max(0) as u32;
        (x2 > x1 && y2 > y1).then_some((x1, y1, x2, y2))
    }

    /// Source-over one straight-alpha colour at `coverage` (0..1).
    fn blend(&mut self, x: u32, y: u32, c: Rgba, coverage: f64) {
        if coverage <= 0.0 {
            return;
        }
        let sa = c[3] as f64 / 255.0 * coverage.min(1.0);
        let i = (y as usize * self.w as usize + x as usize) * 4;
        let px = &mut self.px[i..i + 4];
        let keep = 1.0 - sa;
        for (ch, src) in [(0, c[2]), (1, c[1]), (2, c[0])] {
            px[ch] = (src as f64 * sa + px[ch] as f64 * keep).round().min(255.0) as u8;
        }
        px[3] = (255.0 * sa + px[3] as f64 * keep).round().min(255.0) as u8;
    }

    /// Paint by a coverage function over a global box.
    fn cover(&mut self, area: [f64; 4], c: Rgba, f: impl Fn((f64, f64)) -> f64) {
        let Some((x1, y1, x2, y2)) = self.span(area) else {
            return;
        };
        for y in y1..y2 {
            for x in x1..x2 {
                let p = ((self.x0 + x as i32) as f64 + 0.5, (self.y0 + y as i32) as f64 + 0.5);
                let v = f(p);
                self.blend(x, y, c, v);
            }
        }
    }

    pub fn round_rect(&mut self, r: [f64; 4], radius: f64, stroke: f64, color: Rgba, fill: Option<Rgba>) {
        let area = draw::inflate(r, stroke / 2.0 + 1.0);
        if let Some(f) = fill {
            self.cover(area, f, |p| clamp01(0.5 - sd_round_rect(p, r, radius)));
        }
        if stroke > 0.0 {
            self.cover(area, color, |p| {
                clamp01(stroke / 2.0 + 0.5 - sd_round_rect(p, r, radius).abs())
            });
        }
    }

    pub fn ellipse(&mut self, r: [f64; 4], stroke: f64, color: Rgba, fill: Option<Rgba>) {
        let area = draw::inflate(r, stroke / 2.0 + 1.0);
        if let Some(f) = fill {
            self.cover(area, f, |p| clamp01(0.5 - sd_ellipse(p, r)));
        }
        if stroke > 0.0 {
            self.cover(area, color, |p| clamp01(stroke / 2.0 + 0.5 - sd_ellipse(p, r).abs()));
        }
    }

    /// An open polyline, round joins and caps, painted once (no darker joints).
    pub fn path(&mut self, pts: &[(f64, f64)], stroke: f64, color: Rgba) {
        let Some(&first) = pts.first() else {
            return;
        };
        let (mut x1, mut y1, mut x2, mut y2) = (first.0, first.1, first.0, first.1);
        for &(x, y) in pts {
            x1 = x1.min(x);
            y1 = y1.min(y);
            x2 = x2.max(x);
            y2 = y2.max(y);
        }
        let half = stroke / 2.0 + 1.0;
        let Some((cx1, cy1, cx2, cy2)) = self.span([x1 - half, y1 - half, x2 - x1 + 2.0 * half, y2 - y1 + 2.0 * half])
        else {
            return;
        };
        let (bw, bh) = ((cx2 - cx1) as usize, (cy2 - cy1) as usize);
        let mut cov = vec![0f32; bw * bh];
        let segs: Vec<((f64, f64), (f64, f64))> = if pts.len() == 1 {
            vec![(first, first)]
        } else {
            pts.windows(2).map(|w| (w[0], w[1])).collect()
        };
        for (a, b) in segs {
            let r = [
                a.0.min(b.0) - half,
                a.1.min(b.1) - half,
                (a.0 - b.0).abs() + 2.0 * half,
                (a.1 - b.1).abs() + 2.0 * half,
            ];
            let Some((sx1, sy1, sx2, sy2)) = self.span(r) else {
                continue;
            };
            for y in sy1.max(cy1)..sy2.min(cy2) {
                for x in sx1.max(cx1)..sx2.min(cx2) {
                    let p = ((self.x0 + x as i32) as f64 + 0.5, (self.y0 + y as i32) as f64 + 0.5);
                    let v = clamp01(stroke / 2.0 + 0.5 - seg_dist(p, a, b)) as f32;
                    let i = (y - cy1) as usize * bw + (x - cx1) as usize;
                    cov[i] = cov[i].max(v);
                }
            }
        }
        for y in 0..bh {
            for x in 0..bw {
                let v = cov[y * bw + x];
                if v > 0.0 {
                    self.blend(cx1 + x as u32, cy1 + y as u32, color, v as f64);
                }
            }
        }
    }

    /// Blend a text mask (`w * h` coverage bytes) at global `x, y`.
    pub fn mask(&mut self, x: i32, y: i32, w: u32, h: u32, coverage: &[u8], color: Rgba) {
        for my in 0..h {
            for mx in 0..w {
                let v = coverage[(my * w + mx) as usize];
                let (cx, cy) = (x + mx as i32 - self.x0, y + my as i32 - self.y0);
                if v > 0 && cx >= 0 && cy >= 0 && (cx as u32) < self.w && (cy as u32) < self.h {
                    self.blend(cx as u32, cy as u32, color, v as f64 / 255.0);
                }
            }
        }
    }

    /// Every part but the glyphs: shapes, and the backdrops of text boxes.
    pub fn paint(&mut self, parts: &[Part]) {
        for p in parts {
            match p {
                Part::Rect {
                    r,
                    radius,
                    stroke,
                    color,
                    fill,
                } => self.round_rect(*r, *radius, *stroke, *color, *fill),
                Part::Ellipse { r, stroke, color, fill } => self.ellipse(*r, *stroke, *color, *fill),
                Part::Path { pts, stroke, color } => self.path(pts, *stroke, *color),
                Part::Text {
                    r, style, size, accent, ..
                } => {
                    let k = size / LABEL_PX;
                    match style {
                        TextStyle::Label => {
                            self.round_rect(*r, 6.0 * k, 0.0, *accent, Some(draw::theme::BACKDROP));
                            // A thin accent bar on the left edge.
                            let bar = [r[0] + 4.0 * k, r[1] + 6.0 * k, 2.0 * k, (r[3] - 12.0 * k).max(1.0)];
                            self.round_rect(bar, k, 0.0, *accent, Some(*accent));
                        }
                        TextStyle::Card => {
                            let edge = [accent[0], accent[1], accent[2], 0x66];
                            self.round_rect(*r, 10.0 * k, k, edge, Some(draw::theme::BACKDROP));
                        }
                        TextStyle::Badge => {}
                    }
                }
            }
        }
    }
}

/// Where the glyphs of a text part go inside its box (global, fractional).
pub fn text_inner(p: &Part) -> Option<[f64; 4]> {
    let Part::Text { r, style, size, .. } = p else {
        return None;
    };
    let k = size / LABEL_PX;
    Some(match style {
        TextStyle::Label => [r[0] + PAD_X * k, r[1], (r[2] - 2.0 * PAD_X * k).max(1.0), r[3]],
        TextStyle::Card => [
            r[0] + PAD_X * k,
            r[1] + PAD_Y * k + 2.0 * k,
            (r[2] - 2.0 * PAD_X * k).max(1.0),
            (r[3] - 2.0 * PAD_Y * k - 4.0 * k).max(1.0),
        ],
        TextStyle::Badge => *r,
    })
}

/// Text size in pixels: `(text, style, font size, max width) -> (w, h)`.
pub type Measure<'a> = dyn FnMut(&str, TextStyle, f64, f64) -> (f64, f64) + 'a;

/// Fit each text box to its measured text (`measure(text, style, size,
/// max_width) -> (w, h)` in pixels): it only shrinks, never grows, and
/// keeps its side (`Align`). Labels keep their centre line, cards their top.
pub fn fit_texts(parts: &mut [Part], measure: &mut Measure) {
    for p in parts.iter_mut() {
        let inner = text_inner(p);
        let Part::Text {
            r,
            text,
            style,
            size,
            align,
            ..
        } = p
        else {
            continue;
        };
        if *style == TextStyle::Badge {
            continue;
        }
        let Some(inner) = inner else { continue };
        let (tw, th) = measure(text, *style, *size, inner[2]);
        let k = *size / LABEL_PX;
        let w = (tw + 2.0 * PAD_X * k + 2.0).min(r[2]);
        let h = match style {
            TextStyle::Card => (th + 2.0 * PAD_Y * k + 6.0 * k).min(r[3]),
            _ => r[3],
        };
        let x = match align {
            Align::Left => r[0],
            Align::Center => r[0] + (r[2] - w) / 2.0,
            Align::Right => r[0] + r[2] - w,
        };
        *r = [x, r[1], w, h];
    }
}

/// The pixel box (`[x, y, w, h]`) the parts cover, inside `bounds`. None
/// when nothing shows.
pub fn pixel_extent(parts: &[Part], bounds: [f64; 4]) -> Option<[i32; 4]> {
    let e = parts.iter().map(Part::extent).reduce(draw::union)?;
    let x1 = e[0].max(bounds[0]).floor();
    let y1 = e[1].max(bounds[1]).floor();
    let x2 = (e[0] + e[2]).min(bounds[0] + bounds[2]).ceil();
    let y2 = (e[1] + e[3]).min(bounds[1] + bounds[3]).ceil();
    (x2 > x1 && y2 > y1).then_some([x1 as i32, y1 as i32, (x2 - x1) as i32, (y2 - y1) as i32])
}

#[cfg(windows)]
pub use os::{WinDraw, probe};

#[cfg(windows)]
mod os {
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};
    use std::sync::mpsc::{Receiver, Sender, channel, sync_channel};
    use std::sync::{Arc, Mutex};
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    use freefall_client_core::backend::Draw;
    use freefall_client_core::draw::{self, Part, Scene, TextStyle};
    use windows::Win32::Foundation::{
        COLORREF, ERROR_CLASS_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
    };
    use windows::Win32::Graphics::Gdi::{
        AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
        CLIP_DEFAULT_PRECIS, CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS,
        DRAW_TEXT_FORMAT, DT_CALCRECT, DT_CENTER, DT_EDITCONTROL, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE,
        DT_VCENTER, DT_WORDBREAK, DeleteDC, DeleteObject, DrawTextW, GdiFlush, GetDC, GetTextFaceW, HDC, HFONT,
        HGDIOBJ, MONITOR_DEFAULTTONEAREST, MonitorFromPoint, OUT_TT_PRECIS, ReleaseDC, SelectObject, SetBkMode,
        SetTextColor, TRANSPARENT,
    };
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, TreeScope_Descendants, UIA_IsPasswordPropertyId,
    };
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GA_ROOT, GetAncestor, GetMessageW,
        GetWindowThreadProcessId, HTTRANSPARENT, HWND_TOPMOST, IsWindowVisible, MA_NOACTIVATE, MSG, PM_NOREMOVE,
        PeekMessageW, PostThreadMessageW, RegisterClassExW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SetWindowDisplayAffinity, SetWindowPos, ShowWindow, ULW_ALPHA, UpdateLayeredWindow, WDA_EXCLUDEFROMCAPTURE,
        WM_APP, WM_MOUSEACTIVATE, WM_NCHITTEST, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WindowFromPoint,
    };
    use windows::core::{PCWSTR, w};

    use super::{Canvas, fit_texts, pixel_extent, text_inner};

    const CLASS: PCWSTR = w!("FreefallDrawLayer");
    /// Posted to the UI thread: a new scene (or quit) is in the channel.
    const WM_SCENE: u32 = WM_APP + 1;
    /// How long a window's password-field frames are reused (one batch).
    const FIELDS_TTL: Duration = Duration::from_millis(1500);

    fn err(what: &'static str) -> impl Fn(windows::core::Error) -> String {
        move |e| format!("drawing layer: {what}: {e}")
    }

    extern "system" fn wndproc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match msg {
            // Never hit, never activated: the pointer goes to what is below.
            WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            // SAFETY: the default handling for this window's own messages.
            _ => unsafe { DefWindowProcW(h, msg, w, l) },
        }
    }

    fn register() -> Result<(), String> {
        // SAFETY: a static class name and a valid window procedure.
        unsafe {
            let module = GetModuleHandleW(None).map_err(err("module"))?;
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wndproc),
                hInstance: module.into(),
                lpszClassName: CLASS,
                ..Default::default()
            };
            if RegisterClassExW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err(format!("drawing layer: register class: {:?}", GetLastError()));
            }
        }
        Ok(())
    }

    /// The layer window, hidden, already left out of capture. Fails (and
    /// leaves no window) when the system cannot exclude it from capture.
    fn create_window() -> Result<HWND, String> {
        // SAFETY: the class is registered; a top-level window of this thread.
        unsafe {
            let module = GetModuleHandleW(None).map_err(err("module"))?;
            let h = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                CLASS,
                w!("Freefall drawings"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(module.into()),
                None,
            )
            .map_err(err("create window"))?;
            if let Err(e) = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE) {
                let _ = DestroyWindow(h);
                return Err(format!(
                    "this Windows cannot leave a window out of screen capture (WDA_EXCLUDEFROMCAPTURE: {e}); \
                     needs Windows 10 2004 or later"
                ));
            }
            Ok(h)
        }
    }

    /// Check once, at startup, that a layer window can be left out of
    /// capture (a hidden window, destroyed at once). The real window comes
    /// with the first drawing.
    pub fn probe() -> Result<WinDraw, String> {
        register()?;
        let h = create_window()?;
        // SAFETY: the window this thread just created.
        let _ = unsafe { DestroyWindow(h) };
        Ok(WinDraw {
            ui: None,
            shared: Arc::new(Shared::default()),
            uia: None,
            fields: HashMap::new(),
            sent: 0,
        })
    }

    #[derive(Default)]
    struct Shared {
        /// The layer window now, 0 when there is none.
        hwnd: AtomicIsize,
        /// The last scene the UI thread finished.
        done: AtomicU64,
        /// The window could not be made (capture exclusion refused).
        failed: Mutex<Option<String>>,
    }

    enum Msg {
        Show(Box<Scene>, u64),
        Quit,
    }

    struct Ui {
        tx: Sender<Msg>,
        thread: u32,
        join: Option<JoinHandle<()>>,
    }

    impl Ui {
        fn post(&self, m: Msg) {
            if self.tx.send(m).is_ok() {
                // SAFETY: the UI thread's id; it created its queue before reporting it.
                let _ = unsafe { PostThreadMessageW(self.thread, WM_SCENE, WPARAM(0), LPARAM(0)) };
            }
        }
    }

    /// The `Draw` backend: the UI thread (started on the first drawing) and
    /// the password-field lookup (UI Automation, on the session's thread).
    pub struct WinDraw {
        ui: Option<Ui>,
        shared: Arc<Shared>,
        uia: Option<IUIAutomation>,
        fields: HashMap<isize, (Instant, Vec<[f64; 4]>)>,
        sent: u64,
    }

    impl WinDraw {
        /// The layer window now (0: none). For tests and diagnostics.
        pub fn hwnd(&self) -> isize {
            self.shared.hwnd.load(Ordering::SeqCst)
        }

        /// Wait until the UI thread has shown the last scene handed to it.
        pub fn flush(&self, timeout: Duration) -> bool {
            let end = Instant::now() + timeout;
            while self.shared.done.load(Ordering::SeqCst) < self.sent {
                if Instant::now() > end {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            true
        }

        fn start(&mut self) -> Result<&Ui, String> {
            if self.ui.is_none() {
                let (tx, rx) = channel();
                let (ready_tx, ready_rx) = sync_channel(1);
                let shared = self.shared.clone();
                let join = std::thread::Builder::new()
                    .name("freefall-draw".into())
                    .stack_size(1 << 20)
                    .spawn(move || ui_main(rx, shared, ready_tx))
                    .map_err(|e| format!("drawing layer: thread: {e}"))?;
                let thread = ready_rx
                    .recv_timeout(Duration::from_secs(5))
                    .map_err(|_| "drawing layer: the UI thread did not start".to_string())?;
                self.ui = Some(Ui {
                    tx,
                    thread,
                    join: Some(join),
                });
            }
            Ok(self.ui.as_ref().unwrap())
        }

        fn uia(&mut self) -> Result<&IUIAutomation, String> {
            if self.uia.is_none() {
                // SAFETY: COM is initialized on the session's thread (win::init).
                let uia: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }
                    .map_err(err("CUIAutomation"))?;
                self.uia = Some(uia);
            }
            Ok(self.uia.as_ref().unwrap())
        }

        /// Frames of the password fields in one top-level window.
        fn window_fields(&mut self, root: HWND) -> Result<Vec<[f64; 4]>, String> {
            let key = root.0 as isize;
            if let Some((at, f)) = self.fields.get(&key)
                && at.elapsed() < FIELDS_TTL
            {
                return Ok(f.clone());
            }
            let uia = self.uia()?.clone();
            let mut out = Vec::new();
            // SAFETY: UIA calls on this thread's client; only IsPassword and
            // bounding rectangles are read, never a name or a value.
            unsafe {
                let el = uia.ElementFromHandle(root).map_err(err("element"))?;
                let cond = uia
                    .CreatePropertyCondition(UIA_IsPasswordPropertyId, &VARIANT::from(true))
                    .map_err(err("condition"))?;
                let found = el.FindAll(TreeScope_Descendants, &cond).map_err(err("find"))?;
                for i in 0..found.Length().map_err(err("length"))? {
                    let r = found.GetElement(i).and_then(|e| e.CurrentBoundingRectangle());
                    if let Ok(r) = r {
                        out.push([
                            r.left as f64,
                            r.top as f64,
                            (r.right - r.left) as f64,
                            (r.bottom - r.top) as f64,
                        ]);
                    }
                }
            }
            self.fields.retain(|_, (at, _)| at.elapsed() < FIELDS_TTL);
            self.fields.insert(key, (Instant::now(), out.clone()));
            Ok(out)
        }
    }

    impl Draw for WinDraw {
        fn show(&mut self, scene: &Scene) -> Result<(), String> {
            if let Some(why) = self.shared.failed.lock().unwrap().clone() {
                return Err(why);
            }
            if scene.drawings.is_empty() && self.ui.is_none() {
                return Ok(()); // nothing shown, nothing to hide
            }
            self.sent += 1;
            let generation = self.sent;
            self.start()?.post(Msg::Show(Box::new(scene.clone()), generation));
            Ok(())
        }

        fn scale(&self, bounds: [f64; 4]) -> f64 {
            let p = POINT {
                x: (bounds[0] + bounds[2] / 2.0) as i32,
                y: (bounds[1] + bounds[3] / 2.0) as i32,
            };
            let (mut x, mut y) = (96u32, 96u32);
            // SAFETY: plain queries on a monitor handle.
            let ok = unsafe {
                GetDpiForMonitor(
                    MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST),
                    MDT_EFFECTIVE_DPI,
                    &mut x,
                    &mut y,
                )
            };
            if ok.is_ok() && x > 0 { x as f64 / 96.0 } else { 1.0 }
        }

        fn secure_fields(&mut self, area: [f64; 4]) -> Result<Vec<[f64; 4]>, String> {
            // The windows under the drawing: its centre, corners and edge middles.
            let (x, y, w, h) = (area[0], area[1], area[2], area[3]);
            let mut roots: Vec<HWND> = Vec::new();
            // SAFETY: read-only window queries.
            let me = unsafe { GetCurrentProcessId() };
            for (fx, fy) in [
                (0.5, 0.5),
                (0.0, 0.0),
                (1.0, 0.0),
                (0.0, 1.0),
                (1.0, 1.0),
                (0.5, 0.0),
                (0.5, 1.0),
                (0.0, 0.5),
                (1.0, 0.5),
            ] {
                let p = POINT {
                    x: (x + (w - 1.0).max(0.0) * fx) as i32,
                    y: (y + (h - 1.0).max(0.0) * fy) as i32,
                };
                // SAFETY: read-only window queries; a stale handle fails harmlessly.
                unsafe {
                    let root = GetAncestor(WindowFromPoint(p), GA_ROOT);
                    if root.is_invalid() || roots.contains(&root) {
                        continue;
                    }
                    let mut pid = 0u32;
                    GetWindowThreadProcessId(root, Some(&mut pid));
                    if pid != me {
                        roots.push(root);
                    }
                }
            }
            let mut out = Vec::new();
            for root in roots {
                out.extend(self.window_fields(root)?);
            }
            Ok(out)
        }
    }

    impl Drop for WinDraw {
        fn drop(&mut self) {
            if let Some(mut ui) = self.ui.take() {
                ui.post(Msg::Quit);
                if let Some(j) = ui.join.take() {
                    let _ = j.join();
                }
            }
        }
    }

    /// The UI thread: sleeps in GetMessage, paints when a scene arrives.
    fn ui_main(rx: Receiver<Msg>, shared: Arc<Shared>, ready: std::sync::mpsc::SyncSender<u32>) {
        let mut msg = MSG::default();
        // SAFETY: creates this thread's message queue before its id is handed out.
        unsafe {
            let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
            let _ = ready.send(GetCurrentThreadId());
        }
        let mut layer = Layer::new();
        // SAFETY: this thread's own message loop.
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
            if msg.hwnd.is_invalid() && msg.message == WM_SCENE {
                let (mut last, mut quit) = (None, false);
                while let Ok(m) = rx.try_recv() {
                    match m {
                        Msg::Show(s, g) => last = Some((s, g)),
                        Msg::Quit => quit = true,
                    }
                }
                if quit {
                    break;
                }
                if let Some((scene, generation)) = last {
                    if let Err(e) = layer.render(&scene) {
                        *shared.failed.lock().unwrap() = Some(e);
                    }
                    shared
                        .hwnd
                        .store(layer.hwnd.map_or(0, |h| h.0 as isize), Ordering::SeqCst);
                    shared.done.store(generation, Ordering::SeqCst);
                }
            } else {
                // SAFETY: a message for one of this thread's windows.
                unsafe { DispatchMessageW(&msg) };
            }
        }
        layer.close();
        shared.hwnd.store(0, Ordering::SeqCst);
    }

    /// The window and the GDI objects of the UI thread.
    struct Layer {
        hwnd: Option<HWND>,
        dc: HDC,
        fonts: HashMap<(u32, bool), HFONT>,
    }

    impl Layer {
        fn new() -> Layer {
            Layer {
                hwnd: None,
                // SAFETY: a memory DC owned by this thread, deleted in close().
                dc: unsafe { CreateCompatibleDC(None) },
                fonts: HashMap::new(),
            }
        }

        fn close(&mut self) {
            self.hide();
            // SAFETY: objects this thread created.
            unsafe {
                for (_, f) in self.fonts.drain() {
                    let _ = DeleteObject(f.into());
                }
                let _ = DeleteDC(self.dc);
            }
        }

        /// Destroy the window: nothing is drawn, nothing is held.
        fn hide(&mut self) {
            if let Some(h) = self.hwnd.take() {
                // SAFETY: the window this thread created.
                let _ = unsafe { DestroyWindow(h) };
            }
        }

        fn font(&mut self, size: f64, bold: bool) -> HFONT {
            let px = size.round().max(6.0) as u32;
            if let Some(f) = self.fonts.get(&(px, bold)) {
                return *f;
            }
            let make = |face: PCWSTR| {
                // SAFETY: a plain font description; the handle is kept and deleted in close().
                unsafe {
                    CreateFontW(
                        -(px as i32),
                        0,
                        0,
                        0,
                        if bold { 600 } else { 400 },
                        0,
                        0,
                        0,
                        DEFAULT_CHARSET,
                        OUT_TT_PRECIS,
                        CLIP_DEFAULT_PRECIS,
                        ANTIALIASED_QUALITY,
                        0,
                        face,
                    )
                }
            };
            let mut f = make(w!("Segoe UI Variable Text"));
            // Before Windows 11: Segoe UI.
            let mut face = [0u16; 64];
            // SAFETY: the font is selected into this thread's memory DC to read its face.
            let n = unsafe {
                let old = SelectObject(self.dc, f.into());
                let n = GetTextFaceW(self.dc, Some(&mut face));
                SelectObject(self.dc, old);
                n
            };
            if !String::from_utf16_lossy(&face[..n.max(0) as usize]).starts_with("Segoe UI Variable") {
                // SAFETY: the font made above, replaced.
                let _ = unsafe { DeleteObject(f.into()) };
                f = make(w!("Segoe UI"));
            }
            self.fonts.insert((px, bold), f);
            f
        }

        fn flags(style: TextStyle) -> DRAW_TEXT_FORMAT {
            match style {
                TextStyle::Label => DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_NOPREFIX | DT_END_ELLIPSIS,
                TextStyle::Card => DT_WORDBREAK | DT_EDITCONTROL | DT_LEFT | DT_NOPREFIX,
                TextStyle::Badge => DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_NOPREFIX,
            }
        }

        fn measure(&mut self, text: &str, style: TextStyle, size: f64, max_w: f64) -> (f64, f64) {
            let font = self.font(size, style != TextStyle::Card);
            let mut wide: Vec<u16> = text.encode_utf16().collect();
            let mut rc = RECT {
                left: 0,
                top: 0,
                right: max_w.max(1.0) as i32,
                bottom: 0,
            };
            // SAFETY: this thread's memory DC and font.
            unsafe {
                let old = SelectObject(self.dc, font.into());
                DrawTextW(self.dc, &mut wide, &mut rc, Self::flags(style) | DT_CALCRECT);
                SelectObject(self.dc, old);
            }
            ((rc.right - rc.left) as f64, (rc.bottom - rc.top) as f64)
        }

        /// A 32-bpp top-down DIB section of `w * h` and its bits.
        fn dib(&self, w: i32, h: i32) -> Result<(HGDIOBJ, *mut u8), String> {
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            // SAFETY: a fresh DIB section; freed by the caller with DeleteObject.
            let bmp = unsafe { CreateDIBSection(Some(self.dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) }
                .map_err(err("bitmap"))?;
            if bits.is_null() {
                return Err("drawing layer: bitmap without bits".into());
            }
            Ok((bmp.into(), bits as *mut u8))
        }

        /// Glyph coverage of `text` in a `w * h` box (grayscale antialiasing).
        fn glyphs(&mut self, text: &str, style: TextStyle, size: f64, w: i32, h: i32) -> Result<Vec<u8>, String> {
            let font = self.font(size, style != TextStyle::Card);
            let (bmp, bits) = self.dib(w, h)?;
            let n = (w * h) as usize;
            let mut wide: Vec<u16> = text.encode_utf16().collect();
            let mut rc = RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            };
            // SAFETY: the DIB and font are selected into this thread's DC for
            // the draw, read back after GdiFlush, then released.
            unsafe {
                std::ptr::write_bytes(bits, 0, n * 4);
                let old_bmp = SelectObject(self.dc, bmp);
                let old_font = SelectObject(self.dc, font.into());
                SetTextColor(self.dc, COLORREF(0x00FF_FFFF));
                SetBkMode(self.dc, TRANSPARENT);
                DrawTextW(self.dc, &mut wide, &mut rc, Self::flags(style));
                let _ = GdiFlush();
                let px = std::slice::from_raw_parts(bits, n * 4);
                let cov = px.chunks_exact(4).map(|p| p[0].max(p[1]).max(p[2])).collect();
                SelectObject(self.dc, old_font);
                SelectObject(self.dc, old_bmp);
                let _ = DeleteObject(bmp);
                Ok(cov)
            }
        }

        fn render(&mut self, scene: &Scene) -> Result<(), String> {
            if scene.drawings.is_empty() {
                self.hide();
                return Ok(());
            }
            let k = scene.scale;
            let mut parts: Vec<Part> = scene
                .drawings
                .iter()
                .flat_map(|d| draw::layout(d, k, scene.bounds))
                .collect();
            fit_texts(&mut parts, &mut |t, style, size, max_w| {
                self.measure(t, style, size, max_w)
            });
            let Some(bb) = pixel_extent(&parts, scene.bounds) else {
                self.hide();
                return Ok(());
            };
            let mut canvas = Canvas::new(bb);
            canvas.paint(&parts);
            for p in &parts {
                let (Some(inner), Part::Text { text, style, size, .. }) = (text_inner(p), p) else {
                    continue;
                };
                let (x, y) = (inner[0].round() as i32, inner[1].round() as i32);
                let (w, h) = (inner[2].round().max(1.0) as i32, inner[3].round().max(1.0) as i32);
                let cov = self.glyphs(text, *style, *size, w, h)?;
                canvas.mask(x, y, w as u32, h as u32, &cov, draw::theme::TEXT);
            }
            let h = match self.hwnd {
                Some(h) => h,
                None => {
                    let h = create_window()?;
                    self.hwnd = Some(h);
                    h
                }
            };
            self.present(h, &canvas)
        }

        fn present(&mut self, hwnd: HWND, c: &Canvas) -> Result<(), String> {
            let (bmp, bits) = self.dib(c.w as i32, c.h as i32)?;
            // SAFETY: the canvas fits the DIB (same size, 4 bytes a pixel); the
            // DIB is selected for the update only, then freed. The window keeps
            // its own copy.
            unsafe {
                std::ptr::copy_nonoverlapping(c.px.as_ptr(), bits, c.px.len());
                let old = SelectObject(self.dc, bmp);
                let screen = GetDC(None);
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let done = UpdateLayeredWindow(
                    hwnd,
                    Some(screen),
                    Some(&POINT { x: c.x0, y: c.y0 }),
                    Some(&SIZE {
                        cx: c.w as i32,
                        cy: c.h as i32,
                    }),
                    Some(self.dc),
                    Some(&POINT { x: 0, y: 0 }),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );
                ReleaseDC(None, screen);
                SelectObject(self.dc, old);
                let _ = DeleteObject(bmp);
                done.map_err(err("update"))?;
                if !IsWindowVisible(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                }
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use freefall_client_core::draw::{Drawing, Shape, theme};

    const MAGENTA: Rgba = [0xFF, 0x00, 0xFF, 0xFF];

    fn at(c: &Canvas, x: i32, y: i32) -> [u8; 4] {
        let i = (((y - c.y0) as u32 * c.w + (x - c.x0) as u32) * 4) as usize;
        [c.px[i], c.px[i + 1], c.px[i + 2], c.px[i + 3]]
    }

    #[test]
    fn strokes_cover_the_outline_and_leave_the_inside_clear() {
        let mut c = Canvas::new([100, 100, 200, 200]);
        c.round_rect([120.0, 120.0, 100.0, 60.0], 0.0, 4.0, MAGENTA, None);
        // Premultiplied BGRA: opaque magenta on the edge, nothing inside or outside.
        assert_eq!(at(&c, 150, 120), [0xFF, 0x00, 0xFF, 0xFF]);
        assert_eq!(at(&c, 170, 150), [0, 0, 0, 0]);
        assert_eq!(at(&c, 110, 110), [0, 0, 0, 0]);
        // A half-covered edge pixel is premultiplied (colour <= alpha).
        let mut soft = Canvas::new([0, 0, 20, 20]);
        soft.ellipse([2.3, 2.3, 15.0, 15.0], 1.0, theme::BLUE, None);
        for px in soft.px.chunks_exact(4) {
            assert!(px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3], "{px:?}");
        }
        assert!(soft.px.chunks_exact(4).any(|p| p[3] > 0 && p[3] < 255), "antialiased");
    }

    #[test]
    fn fills_paths_and_masks_blend_source_over() {
        let mut c = Canvas::new([0, 0, 40, 40]);
        c.round_rect([0.0, 0.0, 40.0, 40.0], 6.0, 0.0, MAGENTA, Some(theme::BACKDROP));
        let back = at(&c, 20, 20);
        assert_eq!(back[3], theme::BACKDROP[3]);
        c.path(&[(5.0, 20.0), (35.0, 20.0), (35.0, 5.0)], 3.0, MAGENTA);
        assert_eq!(at(&c, 20, 20), [0xFF, 0x00, 0xFF, 0xFF], "opaque stroke wins");
        assert_eq!(at(&c, 35, 20), [0xFF, 0x00, 0xFF, 0xFF], "the joint is painted once");
        let before = at(&c, 12, 30);
        c.mask(11, 30, 2, 1, &[255, 0], theme::TEXT);
        assert_eq!(at(&c, 11, 30)[3], 255);
        assert_eq!(at(&c, 12, 30), before, "zero coverage leaves the pixel");
    }

    #[test]
    fn text_boxes_shrink_to_the_text_and_keep_their_side() {
        let text = |align| Part::Text {
            r: [100.0, 100.0, 300.0, 32.0],
            text: "Save".into(),
            style: TextStyle::Label,
            size: 14.0,
            align,
            accent: theme::BLUE,
        };
        let mut parts = vec![text(Align::Left), text(Align::Center), text(Align::Right)];
        fit_texts(&mut parts, &mut |_, _, _, _| (40.0, 18.0));
        let rects: Vec<[f64; 4]> = parts.iter().map(Part::extent).collect();
        assert_eq!(rects[0], [100.0, 100.0, 62.0, 32.0]);
        assert_eq!(rects[1][0] + rects[1][2] / 2.0, 250.0);
        assert_eq!(rects[2][0] + rects[2][2], 400.0);
        // Never grows past the box the password-field check used.
        let mut wide = vec![text(Align::Left)];
        fit_texts(&mut wide, &mut |_, _, _, _| (5000.0, 18.0));
        assert_eq!(wide[0].extent(), [100.0, 100.0, 300.0, 32.0]);
    }

    #[test]
    fn the_window_is_only_as_big_as_the_drawings_and_stays_on_the_display() {
        let d = Drawing {
            shape: Shape::Box,
            id: None,
            color: MAGENTA,
            width: 4.0,
            keep: false,
            text: None,
            step: None,
            straight: false,
            rect: Some([1800.0, 50.0, 300.0, 100.0]),
            points: Vec::new(),
            on_element: false,
            born: 0.0,
        };
        let bounds = [0.0, 0.0, 1920.0, 1080.0];
        let parts = draw::layout(&d, 1.0, bounds);
        let bb = pixel_extent(&parts, bounds).unwrap();
        assert_eq!(bb, [1797, 47, 123, 106], "clipped at the display's right edge");
        assert!(pixel_extent(&[], bounds).is_none());
        assert!(pixel_extent(&parts, [3000.0, 0.0, 100.0, 100.0]).is_none());
    }
}
