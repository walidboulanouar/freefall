//! The real Windows backends. Compiled on Windows only; every decision they
//! make lives in the OS-neutral modules next to this one, tested on any OS.

pub mod ax;
pub mod capture;
pub mod input;
pub mod jpeg;
pub mod monitor;
pub mod probe;

use freefall_client_core::backend::Backends;
use freefall_client_core::privacy::TargetBinding;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoIncrementMTAUsage, CoInitializeEx};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};

use crate::winlist::{self, ExcludedApps};

/// Once per process, on the thread that runs the session: per-monitor DPI
/// awareness (every coordinate is a physical pixel) and a COM apartment.
pub fn init() -> Result<(), String> {
    // SAFETY: process-wide settings, called before any window or COM object.
    unsafe {
        // Fails when already set (by a manifest): fine either way.
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        if hr.is_err() {
            return Err(format!("COM: {}", windows::core::Error::from(hr)));
        }
        // The apartment must outlive this thread. windows-rs keeps the WinRT
        // factories it has used for the whole process, and the apartment
        // ends with the last thread that initialized it: the next thread to
        // call through one of them then crashes (an access violation in the
        // second end-to-end test, each on a thread of its own). A usage count
        // that is never given back keeps the apartment for the process.
        let _ = CoIncrementMTAUsage();
    }
    Ok(())
}

/// The app instance for `--private NAME`: the process of the topmost visible
/// window whose executable is NAME.exe (a Store app's through its frame).
/// When none matches, the error lists the windows that were considered.
/// An app excluded with `--exclude-app` is refused, by name or by the image
/// of the instance found.
pub fn find_target(name: &str, excluded: &ExcludedApps) -> Result<TargetBinding, String> {
    winlist::refuse_excluded_target(name, None, excluded)?;
    let target = winlist::find_target_in(
        &probe::raw_windows(),
        name,
        &probe::memo_start_time(),
        &probe::image_path,
        &probe::title,
    )?;
    winlist::refuse_excluded_target(name, probe::image_path(target.pid).as_deref(), excluded)?;
    Ok(target)
}

/// What the Windows binary adds to the shared arguments (lib.rs).
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// `--show-password-managers` was not given.
    pub hide_password_managers: bool,
    /// `--exclude-app`.
    pub excluded: ExcludedApps,
}

/// Capture, UI Automation, input and the process probe. `target` is the
/// bound instance in Private mode; None for full screen.
pub fn backends(target: Option<TargetBinding>, background: bool, options: &Options) -> Result<Backends, String> {
    let blackout = capture::Blackout {
        password_managers: options.hide_password_managers,
        excluded: options.excluded.clone(),
    };
    Ok(Backends {
        capture: Box::new(capture::WinCapture::new(target, blackout)?),
        ax: Box::new(ax::WinAx::new(background, options.excluded.clone())?),
        input: Box::new(input::WinInput::new(options.excluded.clone())),
        probe: Box::new(probe::WinProbe),
    })
}
