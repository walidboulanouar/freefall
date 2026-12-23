//! The drawing layer on a real desktop: shown, left out of capture, never
//! hit by the pointer, never the foreground window.
//!
//! It draws a large magenta box on the primary monitor, lets DWM compose it,
//! grabs a frame through the client's own Windows.Graphics.Capture path and
//! finds no magenta there. As a control, the same window with its capture
//! exclusion lifted does show up in that path. It posts no input. It shows a
//! window and captures the screen, so it only runs when FREEFALL_OVERLAY_E2E=1
//! on a desktop you can give it for a second; elsewhere it returns at once.
#![cfg(windows)]

use std::time::{Duration, Instant};

use freefall_client_core::backend::{Capture, Draw};
use freefall_client_core::draw::{Drawing, Scene, Shape};
use freefall_windows::{overlay, win};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GWL_EXSTYLE, GetAncestor, GetForegroundWindow, GetWindowDisplayAffinity, GetWindowLongPtrW, GetWindowRect,
    IsWindowVisible, SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WindowFromPoint,
};

const MAGENTA: [u8; 4] = [0xFF, 0x00, 0xFF, 0xFF];
/// Stroke of the box, in pixels: a wide solid band.
const BAND: f64 = 24.0;

fn enabled() -> bool {
    if std::env::var("FREEFALL_OVERLAY_E2E").as_deref() != Ok("1") {
        eprintln!("skipped: set FREEFALL_OVERLAY_E2E=1 on a Windows desktop you can give to the test");
        return false;
    }
    true
}

fn working_set_kib() -> u64 {
    let mut c = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    // SAFETY: this process's own counters into a sized struct.
    let _ = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    c.WorkingSetSize as u64 / 1024
}

/// Near-magenta pixels of the captured monitor inside `area` (global pixels).
fn magenta_in(cap: &mut win::capture::WinCapture, area: [i32; 4], fresh_for: Duration) -> usize {
    let end = Instant::now() + fresh_for;
    let mut best = 0;
    loop {
        let (img, rect) = cap.monitor_pixels(1).expect("capture");
        let mut n = 0;
        for y in area[1].max(rect[1])..(area[1] + area[3]).min(rect[3]) {
            for x in area[0].max(rect[0])..(area[0] + area[2]).min(rect[2]) {
                let i = (((y - rect[1]) as u32 * img.width + (x - rect[0]) as u32) * 4) as usize;
                let (b, g, r) = (img.data[i], img.data[i + 1], img.data[i + 2]);
                if r > 200 && b > 200 && g < 80 {
                    n += 1;
                }
            }
        }
        best = best.max(n);
        if Instant::now() >= end {
            return best;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn root_at(x: i32, y: i32) -> isize {
    // SAFETY: read-only window queries.
    unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT).0 as isize }
}

#[test]
fn the_drawing_layer_is_left_out_of_capture_and_never_hit_or_focused() {
    if !enabled() {
        return;
    }
    win::init().unwrap();
    let mut cap = win::capture::WinCapture::new(None).expect("capture");
    let bounds = cap.display_bounds(1).expect("primary monitor");
    let ws_base = working_set_kib();
    let mut layer = overlay::probe().expect("capture exclusion is supported on this Windows");
    let ws_probe = working_set_kib();
    assert_eq!(layer.hwnd(), 0, "no window until the first drawing");

    let k = layer.scale(bounds);
    let boxr = [bounds[0] + 200.0, bounds[1] + 200.0, 600.0, 400.0];
    let magenta_box = Drawing {
        shape: Shape::Box,
        id: None,
        color: MAGENTA,
        width: BAND / k,
        keep: true,
        text: Some("Self-capture test".into()),
        step: None,
        straight: false,
        rect: Some(boxr),
        points: Vec::new(),
        on_element: false,
        born: 0.0,
    };
    let scene = Scene {
        drawings: vec![magenta_box],
        bounds,
        scale: k,
    };
    let empty = Scene {
        drawings: Vec::new(),
        bounds,
        scale: k,
    };
    // Memory first, before any capture readback: showing, then cleared.
    layer.show(&scene).unwrap();
    assert!(layer.flush(Duration::from_secs(3)), "the UI thread painted");
    std::thread::sleep(Duration::from_millis(250));
    let ws_show = working_set_kib();
    layer.show(&empty).unwrap();
    assert!(layer.flush(Duration::from_secs(3)));
    assert_eq!(layer.hwnd(), 0, "window destroyed when the drawings are cleared");
    std::thread::sleep(Duration::from_millis(100));
    let ws_clear = working_set_kib();

    layer.show(&scene).unwrap();
    assert!(layer.flush(Duration::from_secs(3)), "the UI thread painted");
    std::thread::sleep(Duration::from_millis(250)); // DWM composes it
    let hwnd = HWND(layer.hwnd() as *mut _);
    assert!(!hwnd.is_invalid(), "the window exists while something is drawn");

    // SAFETY: read-only queries on the layer window of this process.
    unsafe {
        assert!(IsWindowVisible(hwnd).as_bool(), "shown");
        let mut affinity = 0u32;
        GetWindowDisplayAffinity(hwnd, &mut affinity).unwrap();
        assert_eq!(affinity, WDA_EXCLUDEFROMCAPTURE.0, "left out of capture");
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        for flag in [
            WS_EX_LAYERED,
            WS_EX_TRANSPARENT,
            WS_EX_TOPMOST,
            WS_EX_NOACTIVATE,
            WS_EX_TOOLWINDOW,
        ] {
            assert_ne!(ex & flag.0, 0, "extended style {:#x}", flag.0);
        }
        let mut r = RECT::default();
        GetWindowRect(hwnd, &mut r).unwrap();
        assert!(
            r.left as f64 <= boxr[0] - BAND / 2.0 + 1.0
                && r.right as f64 >= boxr[0] + boxr[2] + BAND / 2.0 - 1.0
                && (r.right - r.left) < (bounds[2] as i32),
            "sized to the drawings, not the monitor: {r:?}"
        );
        assert_ne!(GetForegroundWindow(), hwnd, "never the foreground window");
    }
    let (bx, by) = (boxr[0] as i32, boxr[1] as i32);
    let centre = ((boxr[0] + boxr[2] / 2.0) as i32, (boxr[1] + boxr[3] / 2.0) as i32);
    let on_band = (centre.0, by);
    assert_ne!(
        root_at(centre.0, centre.1),
        hwnd.0 as isize,
        "click-through at the box centre"
    );
    assert_ne!(
        root_at(on_band.0, on_band.1),
        hwnd.0 as isize,
        "click-through on the painted band"
    );

    // The band along the top edge, inside the stroke.
    let band = [bx + 40, by - 8, boxr[2] as i32 - 80, 16];
    let seen = magenta_in(&mut cap, band, Duration::from_millis(300));
    assert_eq!(seen, 0, "no magenta pixel of the layer in the captured frame");

    // Control: the same window without its exclusion is seen by this path.
    // SAFETY: the layer window belongs to this process.
    unsafe { SetWindowDisplayAffinity(hwnd, WDA_NONE).unwrap() };
    let control = magenta_in(&mut cap, band, Duration::from_millis(800));
    // SAFETY: as above.
    unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE).unwrap() };
    assert!(
        control > 1000,
        "the capture path sees the layer when not excluded ({control} px)"
    );
    std::thread::sleep(Duration::from_millis(250));
    assert_eq!(
        magenta_in(&mut cap, band, Duration::from_millis(300)),
        0,
        "excluded again"
    );

    // The password-field lookup reads the windows under a drawing.
    let fields = layer.secure_fields(boxr).expect("password field lookup");

    layer.show(&empty).unwrap();
    assert!(layer.flush(Duration::from_secs(3)));
    assert_eq!(layer.hwnd(), 0);
    drop(layer);
    println!(
        "overlay self-capture: ok; scale {k}; magenta in frame 0 px (control without exclusion {control} px); \
         password fields under the box {}; working set KiB: base {ws_base}, after probe {ws_probe} (+{}), \
         showing {ws_show} (+{}), cleared {ws_clear} (+{})",
        fields.len(),
        ws_probe as i64 - ws_base as i64,
        ws_show as i64 - ws_base as i64,
        ws_clear as i64 - ws_base as i64,
    );
}
