//! Freefall client for Windows.
//!
//! The session, protocol, safety and privacy rules come from
//! `freefall-client-core`. This crate adds the Windows backends:
//!
//! - capture: Windows.Graphics.Capture. Full screen (the default): one
//!   monitor item. Private mode (opt-in): one item per top-level window of
//!   the bound process (pid plus creation time), composited on black; no
//!   window, no frame ([`frame`], [`winlist`], `win::capture`).
//! - accessibility: UI Automation, one cache request on the target's own
//!   windows; password fields are never read, only listed by role and frame
//!   and focused by element ([`uia`], `win::ax`).
//! - input: UIA patterns (Invoke, Toggle, Select, Value, SetFocus) for
//!   element lines and posted window messages for raw lines in background
//!   mode, never moving the pointer ([`background`]); SendInput tagged with
//!   EVENT_TAG only in drive mode, refused while a modifier is held ([`keys`]).
//! - user monitor: low-level keyboard and mouse hooks; Esc twice stops
//!   everything, user input takes over ([`hooks`], `win::monitor`).
//!
//! Everything that decides something is OS-neutral and tested on any OS.
//! The `win` module only calls the Windows APIs and is compiled on Windows
//! (checked from a Mac with `make check-windows`).

pub mod background;
pub mod brain;
pub mod frame;
pub mod hooks;
pub mod keys;
pub mod uia;
pub mod winlist;

#[cfg(windows)]
pub mod win;

use freefall_client_core::consent::Gate;
use freefall_client_core::fakes;
use freefall_client_core::runner::{self, Args, FAKE_TARGET, RunHooks};

pub const CLIENT_NAME: &str = concat!(
    "freefall-windows/",
    env!("CARGO_PKG_VERSION_MAJOR"),
    ".",
    env!("CARGO_PKG_VERSION_MINOR")
);

/// The Windows client's own flags, taken out of the command line before the
/// shared parser sees it (as the Linux client takes `--max-width`).
#[derive(Debug, Clone, PartialEq)]
pub struct WinFlags {
    /// `--exclude-app EXE`, repeatable: blacked out of every frame, never
    /// bound, read or acted on, never named to the brain.
    pub exclude: Vec<String>,
}

pub const WIN_USAGE: &str = "windows: [--exclude-app EXE]... (EXE is never shown, read or acted on)";

/// Shared flags that take a value: their value is skipped, never read as
/// one of ours (`--text --exclude-app` types those words).
const VALUE_FLAGS: [&str; 5] = ["--brain", "--text", "--mode", "--private", "--seconds"];

/// Split `--exclude-app` out of the arguments.
pub fn take_windows_flags(args: Vec<String>) -> Result<(Vec<String>, WinFlags), String> {
    let mut flags = WinFlags { exclude: Vec::new() };
    let mut rest = Vec::with_capacity(args.len());
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--exclude-app" => {
                let name = it
                    .next()
                    .ok_or("--exclude-app needs an executable name, for example KeePassXC.exe")?;
                if name.trim().is_empty() || name.starts_with("--") {
                    return Err(format!("--exclude-app needs an executable name, not {name:?}"));
                }
                flags.exclude.push(name);
            }
            flag if VALUE_FLAGS.contains(&flag) => {
                rest.push(arg);
                rest.extend(it.next());
            }
            _ => rest.push(arg),
        }
    }
    Ok((rest, flags))
}

/// The shared arguments and the backend options for a run with `flags`:
/// excluded apps keep frame blackout on (the session asks the backend for
/// the windows to hide only while it is), and the backend still leaves
/// password managers alone when `--show-password-managers` was given.
#[cfg_attr(not(windows), allow(dead_code))]
fn with_flags(a: &Args, flags: &WinFlags) -> (Args, bool) {
    let hide_password_managers = !a.show_password_managers;
    let mut a = a.clone();
    if !flags.exclude.is_empty() {
        a.show_password_managers = false;
    }
    (a, hide_password_managers)
}

/// The disclosure's line about `--exclude-app` (the terminal only; the brain
/// never hears the names).
pub fn excluded_note(exclude: &[String]) -> String {
    if exclude.is_empty() {
        return String::new();
    }
    format!(
        " Windows of {} are blacked out of every frame and never read or acted on.",
        exclude.join(", ")
    )
}

/// Shown before the first frame: what is shared, with whom, and how to stop.
pub fn disclosure(a: &Args) -> String {
    let what = match &a.private {
        Some(name) => format!("only the windows of {name} (Private mode)"),
        None => "your full screen (display 1)".into(),
    };
    format!(
        "Freefall is sharing {what} with the brain at {} until this run ends. \
         Windows draws a yellow border around what is shared. Press Esc twice to stop everything. \
         Esc twice may not reach Freefall while a window running as administrator has focus; \
         click another window first, or close this terminal to stop.",
        a.brain
    )
}

/// The binary: `--fake` runs the fake backends on any OS; otherwise the real
/// Windows backends (Windows only).
pub fn main() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (args, flags) = match take_windows_flags(args) {
        Ok(split) => split,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let a = match runner::parse_args(&args) {
        Ok(a) => a,
        // --help: the usage on stdout and exit 0, as runner::cli_args.
        Err(e) if e == runner::USAGE => {
            println!("{e}");
            println!("{WIN_USAGE}");
            return 0;
        }
        Err(e) => {
            eprintln!("{e}");
            if e.starts_with("usage:") || e.contains("\nusage:") {
                eprintln!("{WIN_USAGE}");
            }
            return 2;
        }
    };
    let print = |line: String| println!("{line}");
    let result = if a.fake {
        // --fake never starts a brain: it is the Start menu entry's check
        // for one that already answers.
        let backends = fakes::backends(a.private.as_ref().map(|_| FAKE_TARGET)).0;
        runner::run_with_output(CLIENT_NAME, &a, backends, RunHooks::fake(), print).map_err(explain)
    } else {
        run_real(&a, &flags, print)
    };
    runner::exit_code(result)
}

/// A real run, with the bundled brain started first when none listens
/// (public #1213), before anything is shared.
fn run_real(a: &Args, flags: &WinFlags, print: impl FnMut(String)) -> Result<(), String> {
    let exe = std::env::current_exe().unwrap_or_default();
    let ensured = brain::ensure(&a.brain, &exe, brain::START_WAIT)?;
    let mut started = ensured.started;
    if let Some(b) = &started {
        for note in b.notes() {
            eprintln!("brain: {note}");
        }
    }
    // The brain may listen on the next free port (another program held the asked one).
    let a = &Args {
        brain: ensured.url,
        ..a.clone()
    };
    let owner_token = ensured.owner_token;
    // A run without --text only checks the connection: no capture backend,
    // no input hooks; the fake ones stand in and no frame is sent. It still
    // proves the token of the brain this run started.
    let result = if a.text.is_none() {
        let backends = fakes::backends(None).0;
        let hooks = RunHooks {
            owner_token,
            ..RunHooks::fake()
        };
        runner::run_with_output(CLIENT_NAME, a, backends, hooks, print)
    } else {
        real(a, flags, owner_token, print)
    };
    match &mut started {
        // The brain this run started: if it died, its own output says why.
        Some(b) => result.map_err(|e| match b.exited() {
            Some(why) => format!("{e}\n{why}"),
            None => e,
        }),
        None => result.map_err(explain),
    }
}

/// "cannot reach the brain" alone does not say what to do: add how to start
/// one. Only for a brain this run did not start.
pub fn explain(error: String) -> String {
    if error.starts_with("cannot reach the brain:") {
        format!("{error}\n{}", brain::START_HINT)
    } else {
        error
    }
}

#[cfg(windows)]
fn real(a: &Args, flags: &WinFlags, owner_token: Option<String>, output: impl FnMut(String)) -> Result<(), String> {
    win::init()?;
    let (a, hide_password_managers) = with_flags(a, flags);
    let a = &a;
    let options = win::Options {
        hide_password_managers,
        excluded: winlist::ExcludedApps::new(flags.exclude.iter().cloned()),
    };
    let target = a
        .private
        .as_deref()
        .map(|name| win::find_target(name, &options.excluded))
        .transpose()?;
    let background = a.mode == freefall_client_core::protocol::Mode::Background;
    let backends = win::backends(target, background, &options)?;
    let monitor = win::monitor::Monitor::start()?;
    let hooks = RunHooks {
        // Unused without --private (full screen binds nothing).
        target: target.unwrap_or(FAKE_TARGET),
        // The session owns the monitor; the hooks come off when it ends.
        user_events: Box::new(move || monitor.drain()),
        // What is shared, printed once the user said yes.
        consent: Some(Gate::terminal(a.yes).sharing(disclosure(a) + &excluded_note(&flags.exclude))),
        owner_token,
    };
    runner::run_with_output(CLIENT_NAME, a, backends, hooks, output)
}

#[cfg(not(windows))]
fn real(a: &Args, _: &WinFlags, owner_token: Option<String>, _: impl FnMut(String)) -> Result<(), String> {
    let _ = RunHooks {
        target: FAKE_TARGET,
        user_events: Box::new(Vec::new),
        consent: Some(Gate::terminal(a.yes)),
        owner_token,
    };
    Err("the real Windows backends run on Windows only; use --fake here".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_name_reports_the_package_release() {
        let release = CLIENT_NAME.strip_prefix("freefall-windows/").unwrap();
        assert!(release.split('.').eq(env!("CARGO_PKG_VERSION").split('.').take(2)));
    }

    #[test]
    fn the_disclosure_names_what_is_shared() {
        let full = runner::parse_args(&["--fake".to_string()]).unwrap();
        assert!(disclosure(&full).contains("full screen"));
        assert!(disclosure(&full).contains("Esc twice"));
        assert!(
            disclosure(&full).contains("running as administrator has focus"),
            "the hooks' known gap is said"
        );
        let private = runner::parse_args(&["--private".to_string(), "notepad".to_string()]).unwrap();
        assert!(disclosure(&private).contains("only the windows of notepad"));
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn windows_flags_are_taken_out_before_the_shared_parser() {
        let (rest, flags) = take_windows_flags(s(&[
            "--exclude-app",
            "KeePassXC.exe",
            "--mode",
            "guide",
            "--exclude-app",
            "brave",
            "--text",
            "hi",
        ]))
        .unwrap();
        assert_eq!(rest, s(&["--mode", "guide", "--text", "hi"]));
        assert_eq!(flags.exclude, s(&["KeePassXC.exe", "brave"]));
        assert!(runner::parse_args(&rest).is_ok(), "the shared parser never sees them");
        let (rest, flags) = take_windows_flags(s(&["--fake"])).unwrap();
        assert_eq!(rest, s(&["--fake"]));
        assert!(flags.exclude.is_empty());
        // A shared flag's value is never read as ours.
        let (rest, flags) = take_windows_flags(s(&["--text", "--exclude-app", "--private", "--exclude-app"])).unwrap();
        assert_eq!(rest, s(&["--text", "--exclude-app", "--private", "--exclude-app"]));
        assert!(flags.exclude.is_empty());
    }

    #[test]
    fn bad_windows_flags_say_what_they_need() {
        for (args, want) in [
            (vec!["--exclude-app"], "executable name"),
            (vec!["--exclude-app", ""], "executable name"),
            (vec!["--exclude-app", "--text"], "executable name"),
        ] {
            let e = take_windows_flags(s(&args)).unwrap_err();
            assert!(e.contains(want), "{args:?}: {e}");
        }
    }

    #[test]
    fn excluded_apps_keep_the_blackout_on() {
        let flags = |exclude: &[&str]| WinFlags { exclude: s(exclude) };
        let shown = runner::parse_args(&s(&["--show-password-managers"])).unwrap();
        // --show-password-managers alone: nothing hidden.
        let (a, hide_pm) = with_flags(&shown, &flags(&[]));
        assert!(a.show_password_managers && !hide_pm);
        // With an excluded app the session keeps asking for windows to hide,
        // and the backend leaves password managers out of that list.
        let (a, hide_pm) = with_flags(&shown, &flags(&["brave"]));
        assert!(!a.show_password_managers && !hide_pm);
        let default = runner::parse_args(&[]).unwrap();
        let (a, hide_pm) = with_flags(&default, &flags(&["brave"]));
        assert!(!a.show_password_managers && hide_pm);
        assert!(excluded_note(&[]).is_empty());
        assert!(excluded_note(&s(&["brave", "KeePassXC.exe"])).contains("brave, KeePassXC.exe are blacked out"));
    }

    #[test]
    fn a_refused_brain_says_how_to_start_one() {
        let refused = "cannot reach the brain: connection refused (os error 10061)".to_string();
        let explained = explain(refused.clone());
        assert!(explained.starts_with(&refused));
        assert!(explained.contains("freefall-brain.cmd"), "{explained}");
        assert!(explained.contains("--port"), "{explained}");
        let other = "handshake failed: bad response".to_string();
        assert_eq!(explain(other.clone()), other);
    }

    #[test]
    fn real_backends_say_where_they_run() {
        #[cfg(not(windows))]
        assert!(
            real(
                &runner::parse_args(&[]).unwrap(),
                &take_windows_flags(Vec::new()).unwrap().1,
                None,
                |_| {}
            )
            .unwrap_err()
            .contains("Windows only")
        );
    }
}
