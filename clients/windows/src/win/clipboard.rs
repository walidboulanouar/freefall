//! The clipboard for drive mode's paste (core `paste`): OpenClipboard with
//! a short backoff while another program holds it, a copy of every HGLOBAL
//! format (`keys::saveable_formats`) up to a size cap, the agent's text as
//! CF_UNICODETEXT with the formats that keep it out of clipboard history,
//! cloud sync and clipboard monitors, and the saved copy put back. The
//! clipboard owner is a message-only window that lives for one paste.
//!
//! Formats Windows documents for this: "ExcludeClipboardContentFromMonitorProcessing"
//! (any data), "CanIncludeInClipboardHistory" and "CanUploadToCloudClipboard"
//! (a DWORD 0 each).

use std::time::Duration;

use freefall_client_core::paste::{self, Clipboard, OPEN_BACKOFF_MS, RESTORE_BACKOFF_MS, SaveRefused};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
    SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, HWND_MESSAGE, MSG, PM_REMOVE, PeekMessageW, WINDOW_EX_STYLE,
    WINDOW_STYLE,
};
use windows::core::{PCWSTR, w};

use crate::keys;

const CF_UNICODETEXT: u32 = 13;

/// The clipboard, owned by a message-only window for one paste.
pub struct WinClipboard {
    owner: HWND,
    /// The registered ids of the three private-content formats.
    private: [u32; 3],
}

/// What `save` copied: format ids with GlobalAlloc copies, freed on drop
/// unless `put_back` handed them to the clipboard.
pub struct WinSaved(Vec<(u32, HGLOBAL)>);

impl Drop for WinSaved {
    fn drop(&mut self) {
        for (_, h) in self.0.drain(..) {
            // SAFETY: our own GlobalAlloc copy, never handed to the clipboard.
            unsafe {
                let _ = GlobalFree(Some(h));
            }
        }
    }
}

/// CloseClipboard when dropped.
struct Opened;

impl Drop for Opened {
    fn drop(&mut self) {
        // SAFETY: the clipboard was opened by this thread.
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

impl WinClipboard {
    /// None when the owner window or a format cannot be made (the text is
    /// typed instead).
    pub fn new() -> Option<WinClipboard> {
        // SAFETY: a message-only STATIC window (no class to register), and
        // three format names registered once per session by Windows.
        unsafe {
            let private = [
                RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")),
                RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")),
                RegisterClipboardFormatW(w!("CanUploadToCloudClipboard")),
            ];
            if private.contains(&0) {
                return None;
            }
            let owner = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                PCWSTR::null(),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
            .ok()?;
            Some(WinClipboard { owner, private })
        }
    }

    /// The owner window, to pump while waiting (`pump`).
    pub fn owner(&self) -> HWND {
        self.owner
    }

    fn open(&self, backoff: &[u64]) -> Option<Opened> {
        let owner = self.owner;
        // SAFETY: OpenClipboard with our own window; closed by Opened.
        let opened = paste::open_with_backoff(
            &mut || unsafe { OpenClipboard(Some(owner)) }.is_ok(),
            backoff,
            &mut |ms| std::thread::sleep(Duration::from_millis(ms)),
        );
        opened.then_some(Opened)
    }
}

impl Drop for WinClipboard {
    fn drop(&mut self) {
        // SAFETY: our own window, destroyed on the thread that made it.
        unsafe {
            let _ = DestroyWindow(self.owner);
        }
    }
}

/// Handle messages sent to the owner window (WM_DESTROYCLIPBOARD when
/// another program empties the clipboard), so that program never waits on us.
pub fn pump(owner: HWND) {
    let mut msg = MSG::default();
    // SAFETY: a message loop over our own window's queue.
    unsafe {
        while PeekMessageW(&mut msg, Some(owner), 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&msg);
        }
    }
}

/// A movable block holding `bytes`; None when it cannot be allocated.
fn global(bytes: &[u8]) -> Option<HGLOBAL> {
    // SAFETY: a fresh block of at least bytes.len(), locked only to copy in.
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)).ok()?;
        let p = GlobalLock(h) as *mut u8;
        if p.is_null() {
            let _ = GlobalFree(Some(h));
            return None;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        let _ = GlobalUnlock(h);
        Some(h)
    }
}

/// Hand `h` to the clipboard as `format`; freed here when that fails.
fn set(format: u32, h: HGLOBAL) -> Result<(), String> {
    // SAFETY: on success the clipboard owns the block; on failure it is ours.
    unsafe {
        if let Err(e) = SetClipboardData(format, Some(HANDLE(h.0))) {
            let _ = GlobalFree(Some(h));
            return Err(format!("SetClipboardData({format}): {e}"));
        }
    }
    Ok(())
}

/// A copy of one clipboard format's memory, counting its size into `total`.
fn copy(format: u32, total: &mut usize, max_bytes: usize) -> Result<HGLOBAL, SaveRefused> {
    // SAFETY: the clipboard is open; the source block is only read while locked.
    unsafe {
        let src = HGLOBAL(GetClipboardData(format).map_err(|_| SaveRefused::Unsaveable(format))?.0);
        let size = GlobalSize(src);
        *total = total.saturating_add(size);
        if *total > max_bytes {
            return Err(SaveRefused::TooLarge);
        }
        let from = GlobalLock(src) as *const u8;
        if from.is_null() {
            return Err(SaveRefused::Unsaveable(format));
        }
        let to = GlobalAlloc(GMEM_MOVEABLE, size.max(1));
        let out = match to {
            Ok(dst) => {
                let p = GlobalLock(dst) as *mut u8;
                if p.is_null() {
                    let _ = GlobalFree(Some(dst));
                    Err(SaveRefused::Failed("GlobalLock".into()))
                } else {
                    std::ptr::copy_nonoverlapping(from, p, size);
                    let _ = GlobalUnlock(dst);
                    Ok(dst)
                }
            }
            Err(e) => Err(SaveRefused::Failed(format!("GlobalAlloc: {e}"))),
        };
        let _ = GlobalUnlock(src);
        out
    }
}

impl Clipboard for WinClipboard {
    type Saved = WinSaved;

    fn save(&mut self, max_bytes: usize) -> Result<WinSaved, SaveRefused> {
        let _open = self.open(&OPEN_BACKOFF_MS).ok_or(SaveRefused::Busy)?;
        let mut formats = Vec::new();
        let mut f = 0;
        loop {
            // SAFETY: enumeration while the clipboard is open.
            f = unsafe { EnumClipboardFormats(f) };
            if f == 0 {
                break;
            }
            formats.push(f);
        }
        let wanted = keys::saveable_formats(&formats).map_err(SaveRefused::Unsaveable)?;
        let mut saved = WinSaved(Vec::with_capacity(wanted.len()));
        let mut total = 0usize;
        for f in wanted {
            // On an error `saved` drops and frees what was copied so far.
            let h = copy(f, &mut total, max_bytes)?;
            saved.0.push((f, h));
        }
        Ok(saved)
    }

    fn put_private_text(&mut self, text: &str) -> Result<(), String> {
        let _open = self.open(&OPEN_BACKOFF_MS).ok_or("clipboard busy")?;
        // SAFETY: the clipboard is open by this thread.
        unsafe { EmptyClipboard() }.map_err(|e| format!("EmptyClipboard: {e}"))?;
        // The markers first: a text without them is never left alone.
        for format in self.private {
            set(format, global(&0u32.to_le_bytes()).ok_or("GlobalAlloc")?)?;
        }
        let utf16: Vec<u8> = text
            .encode_utf16()
            .chain(std::iter::once(0))
            .flat_map(u16::to_le_bytes)
            .collect();
        set(CF_UNICODETEXT, global(&utf16).ok_or("GlobalAlloc")?)
    }

    fn put_back(&mut self, mut saved: WinSaved) -> Result<(), String> {
        let _open = self.open(&RESTORE_BACKOFF_MS).ok_or("clipboard busy")?;
        // SAFETY: the clipboard is open by this thread.
        unsafe { EmptyClipboard() }.map_err(|e| format!("EmptyClipboard: {e}"))?;
        // Each block goes to the clipboard (or is freed by `set`): none stays
        // in `saved`, whose drop then frees nothing.
        for (format, h) in saved.0.drain(..) {
            // A format refused here is lost; the rest still go back and the
            // agent's text is already gone (emptied above).
            let _ = set(format, h);
        }
        Ok(())
    }

    fn clear(&mut self) -> Result<(), String> {
        let _open = self.open(&RESTORE_BACKOFF_MS).ok_or("clipboard busy")?;
        // SAFETY: the clipboard is open by this thread.
        unsafe { EmptyClipboard() }.map_err(|e| format!("EmptyClipboard: {e}"))
    }
}
