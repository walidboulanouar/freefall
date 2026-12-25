//! FixtureApp for Windows: the end-to-end test's target. A borderless window
//! (no title bar, so its accessibility tree holds only these controls) with
//! a Name field, a Password field holding a known secret, and a button.
//! It prints `ready pid=N` once shown, `pressed name=TEXT` on every press of
//! the button, and exits by itself after two minutes.
//!
//! `freefall-fixture LAYOUT` shows a window of text boxes instead, without
//! taking the foreground, and prints `boxes HWND...` after the ready line.

#[cfg(not(windows))]
fn main() {
    eprintln!("freefall-fixture is a Win32 app; it runs on Windows only");
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    if let Err(e) = app::run() {
        eprintln!("fixture: {e}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod app {
    use std::io::Write;

    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::{COLOR_WINDOW, HBRUSH};
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
    use windows::Win32::UI::WindowsAndMessaging::{
        BN_CLICKED, BS_PUSHBUTTON, CreateWindowExW, DefWindowProcW, DispatchMessageW, ES_AUTOHSCROLL, ES_AUTOVSCROLL,
        ES_MULTILINE, ES_PASSWORD, ES_READONLY, ES_WANTRETURN, GetDlgItem, GetMessageW, GetWindowTextW, HMENU,
        IDC_ARROW, KillTimer, LoadCursorW, MSG, PostQuitMessage, RegisterClassW, SW_SHOW, SW_SHOWNOACTIVATE, SetTimer,
        ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_COMMAND, WM_DESTROY, WM_TIMER, WNDCLASSW,
        WS_BORDER, WS_CHILD, WS_POPUP, WS_TABSTOP, WS_VISIBLE,
    };
    use windows::core::{PCWSTR, w};

    pub const NAME_ID: i32 = 1;
    pub const PASSWORD_ID: i32 = 2;
    pub const BUTTON_ID: i32 = 3;
    /// The fixture's secret: the test checks it never leaves the client.
    pub const SECRET: &str = "fixture-secret-7f3a";
    const LIFETIME_MS: u32 = 120_000;

    fn text(hwnd: HWND, id: i32) -> String {
        // SAFETY: a child of our own window; the buffer outlives the call.
        unsafe {
            let Ok(child) = GetDlgItem(Some(hwnd), id) else {
                return String::new();
            };
            let mut buf = [0u16; 512];
            let n = GetWindowTextW(child, &mut buf);
            String::from_utf16_lossy(&buf[..n.max(0) as usize])
        }
    }

    extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            WM_COMMAND
                if (wparam.0 & 0xFFFF) as i32 == BUTTON_ID && ((wparam.0 >> 16) & 0xFFFF) as u32 == BN_CLICKED =>
            {
                println!("pressed name={}", text(hwnd, NAME_ID));
                let _ = std::io::stdout().flush();
                LRESULT(0)
            }
            WM_TIMER => {
                // SAFETY: our own window and timer.
                unsafe {
                    let _ = KillTimer(Some(hwnd), 1);
                    PostQuitMessage(0);
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                // SAFETY: ends this thread's message loop.
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            // SAFETY: default handling for everything else.
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    fn child(
        parent: HWND,
        class: PCWSTR,
        title: PCWSTR,
        style: u32,
        id: i32,
        rect: [i32; 4],
    ) -> windows::core::Result<HWND> {
        // SAFETY: a child window of our own top-level window.
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                title,
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
                rect[0],
                rect[1],
                rect[2],
                rect[3],
                Some(parent),
                Some(HMENU(id as isize as *mut _)),
                None,
                None,
            )
        }
    }

    /// The window class and extra style of each box in a layout.
    fn layout(name: &str) -> Option<Vec<(PCWSTR, u32)>> {
        let plain = (w!("EDIT"), 0);
        let password = (w!("EDIT"), ES_PASSWORD as u32);
        let read_only = (w!("EDIT"), ES_READONLY as u32);
        Some(match name {
            "one" => vec![plain],
            "richedit" => vec![(w!("RICHEDIT50W"), 0)],
            "password" => vec![password, plain],
            "password-only" => vec![password],
            "read-only" => vec![read_only],
            "two" => vec![plain, plain],
            // The first sits in a ribbon, as WordPad's font name does.
            "ribbon" => vec![plain, plain],
            _ => return None,
        })
    }

    pub fn run() -> windows::core::Result<()> {
        let arg = std::env::args().nth(1);
        let ribbon = arg.as_deref() == Some("ribbon");
        let boxes = arg.and_then(|name| layout(&name));
        // SAFETY: a plain Win32 window on this thread with its message loop.
        unsafe {
            let _ = LoadLibraryW(w!("msftedit.dll"));
            let instance = GetModuleHandleW(None)?;
            let class = w!("FreefallFixture");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: instance.into(),
                lpszClassName: class,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as isize as *mut _),
                ..Default::default()
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                w!("Freefall Fixture"),
                WS_POPUP | WS_BORDER,
                120,
                120,
                440,
                200,
                None,
                None,
                Some(instance.into()),
                None,
            )?;
            let mut made = Vec::new();
            if let Some(boxes) = &boxes {
                let ribbon_class = w!("UIRibbonCommandBar");
                RegisterClassW(&WNDCLASSW {
                    lpszClassName: ribbon_class,
                    ..wc
                });
                for (i, (class, extra)) in boxes.iter().enumerate() {
                    let style = WS_BORDER.0 | (ES_MULTILINE | ES_WANTRETURN | ES_AUTOVSCROLL) as u32 | extra;
                    // A password box is single-line.
                    let style = if extra & ES_PASSWORD as u32 != 0 {
                        WS_BORDER.0 | extra
                    } else {
                        style
                    };
                    let at = [12, 12 + 60 * i as i32, 400, 50];
                    let parent = if ribbon && i == 0 {
                        child(hwnd, ribbon_class, w!(""), 0, 200, [0, 0, 440, 70])?
                    } else {
                        hwnd
                    };
                    made.push(child(parent, *class, w!(""), style, 10 + i as i32, at)?);
                }
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            } else {
                child(hwnd, w!("STATIC"), w!("Name"), 0, 100, [12, 16, 80, 20])?;
                child(
                    hwnd,
                    w!("EDIT"),
                    w!(""),
                    (WS_BORDER | WS_TABSTOP).0 | ES_AUTOHSCROLL as u32,
                    NAME_ID,
                    [100, 12, 300, 26],
                )?;
                child(hwnd, w!("STATIC"), w!("Password"), 0, 101, [12, 56, 80, 20])?;
                let secret: Vec<u16> = SECRET.encode_utf16().chain(Some(0)).collect();
                child(
                    hwnd,
                    w!("EDIT"),
                    PCWSTR(secret.as_ptr()),
                    (WS_BORDER | WS_TABSTOP).0 | (ES_PASSWORD | ES_AUTOHSCROLL) as u32,
                    PASSWORD_ID,
                    [100, 52, 300, 26],
                )?;
                child(
                    hwnd,
                    w!("BUTTON"),
                    w!("Press me"),
                    WS_TABSTOP.0 | BS_PUSHBUTTON as u32,
                    BUTTON_ID,
                    [100, 110, 140, 34],
                )?;
                let _ = ShowWindow(hwnd, SW_SHOW);
            }
            SetTimer(Some(hwnd), 1, LIFETIME_MS, None);
            println!("ready pid={}", std::process::id());
            if !made.is_empty() {
                let handles: Vec<String> = made.iter().map(|h| (h.0 as isize).to_string()).collect();
                println!("boxes {}", handles.join(" "));
            }
            let _ = std::io::stdout().flush();
            let mut msg = MSG::default();
            // 0 is WM_QUIT and -1 an error: both end the loop (never spin on -1).
            while freefall_windows::hooks::pumped(GetMessageW(&mut msg, None, 0, 0).0)
                == freefall_windows::hooks::Pumped::Message
            {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        Ok(())
    }
}
