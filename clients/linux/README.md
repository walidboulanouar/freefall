# Freefall for Linux

The Linux client: the shared Rust core (`../core`) plus real Linux backends
for X11 and Wayland. One binary, `freefall-linux`, talks to the brain over the
loopback WebSocket like the macOS app does. It is a preview: built and tested
in CI, and still needs more testing on real machines.

```
freefall-linux [--brain ws://127.0.0.1:8765/v1/session] [--text "..."]
               [--mode dry-run|background|guide] [--private NAME|pid:N]
               [--seconds N] [--yes] [--max-width N] [--show-password-managers]
freefall-linux stop            # stop the running client on any desktop
freefall-linux --fake ...      # fake backends, any OS: nothing captured or touched
```

Dry-run is the default. Full screen is the default capture scope; `--private
NAME|pid:N` binds the session to one running app instance (pid plus /proc
start time). `--seconds N` is the task timeout (default 30). `--max-width N`
(320 to 7680) sets the screenshot width cap: frames are scaled down by a whole
factor to at most 1920 px wide by default, and 1280 helps a slow local model
answer sooner. `--fake` uses fixture backends and never touches this computer.

`--mode drive` is refused by this headless client: "drive mode needs the app's
consent flow, which this headless client does not have". `--mode background`
needs `--private`. Command results and replies go to stdout. Exit status is 0
when the task is done, when you stopped it (Esc twice, the stop shortcut,
`freefall-linux stop` or `kill -USR1`), or when there was no `--text` (a
connection check); 1 when the brain stopped the task,
`--seconds` ran out or the run failed, with the reason on stderr; 2 for bad
arguments; 3 when another Freefall's brain refused the run.

## Modes and stop

`--private NAME` matches the process name (`/proc/PID/comm`), the executable
file name, the X11 WM_CLASS and the AT-SPI application name, case-insensitively.
`pid:N` names one process. More than one matching instance is refused, with
the pids listed, and the error suggests `pid:N`. Name lookup waits up to 5
seconds for an app to register on the AT-SPI bus (it often does so only after
the client turns accessibility on). On Wayland, candidates come from AT-SPI
applications only. An unknown name fails with "no app with a window or
accessibility tree has that name".

`--mode dry-run` plans every event and posts nothing. `--mode background`
needs `--private` and a working stop monitor; it acts only on the bound app
through AT-SPI, and refuses keyboard and pointer input ("background mode on
Linux acts on elements only"). `--mode guide` explains only: the client
refuses every acting command itself, and draws no overlay (drawing on screen
is macOS only for now; `TODO(draw)` in `clients/core/src/lines.rs`).

Esc twice stops everything. On X11, XInput2 raw events on the root window
carry the user's input, and XTest input (drive mode) is tagged as the agent's
own. On Wayland, a client cannot see global keys: where available, the
GlobalShortcuts portal binds a stop shortcut the user confirms (preferred
Super+Esc), and any activation stops everything at once; it counts only when
the compositor reports the keys it bound. On any desktop, `freefall-linux stop`
writes `~/.freefall/stop` (the AppImage checks for `libpipewire-0.3.so.0`
first, like its client; created new, mode 0600,
never through a link; `~/.freefall` is 0700 or tightened to 0700); a running
client checks it every 100 ms, removes it and stops everything at once.
`kill -USR1 <pid>` (the pid is printed at start) does the same. A stop file
left from before a run is removed when the run starts. Every real run prints
which stops are active and why one that usually works is missing. Acting
modes need at least one working stop (Esc twice, a bound stop shortcut, or
the stop file and SIGUSR1); without any, only dry-run and guide run, and
acting modes are refused with "needs a way to stop the agent (Esc twice on
X11, a bound stop shortcut on Wayland, or `freefall-linux stop`), and none is
available".

## Privacy and consent

Full-screen sessions never read AT-SPI: the client neither connects to the
accessibility bus nor lists any app's tree.

On X11, Private mode pastes only the target's own window pixmaps (Composite)
onto a black frame. It requires the Composite and Damage extensions and the
AT-SPI bus (at-spi2-core); no window means no frame. A window shows only after
Damage reports the app redrew all of it since its pixmap was made (first
redirect, map or resize). On Wayland, Private mode asks the ScreenCast portal
for a window source. The portal does not say which process owns the window the
user picked, so the binding is the user's pick in the dialog; picking a whole
screen is refused ("Private mode needs a window, and a whole screen was
picked"). The pick is remembered per `--private` name in
`~/.freefall/portal-restore/` (never for `pid:N`), so a later run can reuse it
without the dialog; deleting the file asks again.

Accessibility runs over AT-SPI (D-Bus) only in Private mode, and only for
connections whose pid and /proc start time match the target, checked again for
every bus name met while walking. Password text is never read: no Text call is
made on it, and nothing under it is walked.

On X11, password manager windows (desktop apps such as 1Password, Bitwarden,
KeePassXC, Dashlane, LastPass and Proton Pass, and the system's own password
windows) have their visible part blacked out of every frame, full screen and
Private mode; a window in front covers only what it covers.
`--show-password-managers` turns it off. On Wayland they are not hidden: the
portal hands over finished frames and lists no windows.

No frame is sent before consent, but capture backend initialization can happen
earlier. A real run with `--text` starts its backends first: on X11 the X
connection and stop monitors; on Wayland the screen-share dialog, PipeWire
stream and stop monitors (and PipeWire may already receive frames);
`--private` connects AT-SPI and resolves the target on both. Only then does it
connect and create the session, name every hosted service the brain reports
and the brain itself when `--brain` is on another machine, and wait for Enter
before grabbing and sending the first frame (`--yes` accepts; no terminal and
no `--yes` send no frame). The answer is kept per recipient set in
`~/.freefall/client-consent.json`; a new recipient asks again naming what is
new, and an already accepted set does not. `--fake` runs do not ask. A run
without `--text` connects, prints "connected, no screen sent" and exits: it
sends no frame, and the client builds no screen or input backend for it (on
Wayland, no screen-share dialog).

Owner proof: `AppRun` gives a brain it starts a fresh 32-byte token in
`FREEFALL_OWNER_TOKEN`; the client proves it with HMAC-SHA256 over a fresh
nonce in `session.create` and stops with "brain not verified" before any frame
unless the brain proves it back in `session.created`. A brain the launch did
not start is used but named "brain not verified: this launch did not start the
brain". A token brain serves only the Freefall that started it, so a second
launch is refused with "another Freefall is running" and exits 3.

## What each part does

| Part | X11 | Wayland |
|---|---|---|
| Process identity, window list | top-level windows, `_NET_WM_PID`, pid + /proc start time | AT-SPI applications, pid + /proc start time |
| Capture, full screen | root window, RandR monitors | ScreenCast portal, monitor source, PipeWire (`pipewire` feature) |
| Capture, Private mode | target's window pixmaps (Composite) on a black frame; shows after Damage reports a full redraw | ScreenCast portal, window source (the compositor streams that one window) |
| Accessibility (Private only) | AT-SPI over zbus, only target connections (pid + start time), password text never read; full screen never touches AT-SPI | same |
| Act, background | AT-SPI Action (a press-like action only), EditableText, Component.GrabFocus; pointer and keyboard refused | same |
| Act, drive (not exposed) | Backend exists (XTest; refused while the user holds a modifier), but the headless CLI refuses `--mode drive` | Backend exists (RemoteDesktop portal), but the headless CLI refuses `--mode drive` |
| Stop monitor | XInput2 raw events; XTest input tagged as the agent's; `freefall-linux stop` / SIGUSR1 | GlobalShortcuts stop shortcut (default Super+Esc); counts only when bound keys are reported; `freefall-linux stop` / SIGUSR1 |

## Build and test

```
make build-clients      # release binaries
make test-linux         # Linux crate unit tests, on any OS (Xvfb e2e skipped unless enabled)
make check-linux        # type-check the real backends for x86_64 Linux from any OS
make e2e-linux          # Linux only integration test: real backends against Xvfb, at-spi2-core and GTK windows
make appimage-linux     # Linux x86_64 only: .scratch/appimage/Freefall-x86_64.AppImage
```

`make test-linux` uses the cargo on PATH and runs the crate's cross-platform
tests (pure rules and the fake backends in `core/src/fakes.rs`); the Xvfb
integration test `tests/xvfb_e2e.rs` is Linux only and skipped unless
`make e2e-linux` sets `FREEFALL_LINUX_E2E=1`. `make check-linux` (like
`check-windows`) needs rustup and installs the pinned toolchain 1.98.1 and the
`x86_64-unknown-linux-gnu` target, then type-checks `freefall-linux` and
`freefall-client-core` with that toolchain's cargo.

`make e2e-linux` runs `scripts/e2e.sh` on Linux only and needs the `venv`
target plus Xvfb, at-spi2-core, dbus, dbus-x11, python3-gi and gir1.2-gtk-3.0.
It starts Xvfb, an AT-SPI bus and two GTK fixture windows (the target and
another app stacked over it) in a private D-Bus session, then runs
`tests/xvfb_e2e.rs`.

Wayland capture needs the `pipewire` feature, which needs
`libpipewire-0.3-dev` and clang:

```
cargo build --locked --manifest-path clients/Cargo.toml -p freefall-linux --features pipewire
```

A plain build has no Wayland capture and fails at start with "this build has
no PipeWire support (Wayland capture); rebuild with --features pipewire".
`--fake` runs on any OS and with any build, capturing nothing and touching
nothing.

## Packaging and runtime

`make appimage-linux` runs `clients/linux/packaging/build-appimage.sh` on
Linux x86_64 only. It builds `.scratch/appimage/Freefall-x86_64.AppImage`
(the client plus the brain on a standalone CPython, pinned dependencies):
builds only, never uploads or publishes. The release job copies it as
`Freefall-linux-x86_64.AppImage`.

`AppRun` starts a brain on 127.0.0.1:8765 when none is listening (with a fresh
owner token and `serve --only-named-hosted`) and runs the client;
`Freefall.AppImage brain` and `Freefall.AppImage client` run one part by hand.
Wayland capture links against PipeWire's system library, which is not bundled:
it must match the host's PipeWire. Without `libpipewire-0.3.so.0`, the
AppImage prints the install command for your distribution (from
`/etc/os-release`, or a generic hint) and exits 1 instead of a loader error.

X11 needs an X server; Private mode also needs Composite, Damage and the
AT-SPI bus. Wayland needs an xdg-desktop-portal backend with ScreenCast and
`libpipewire-0.3.so.0`. GlobalShortcuts is an optional stop shortcut: acting
modes need any working stop (Esc twice via XInput2, a GlobalShortcuts stop
shortcut, or the stop file and SIGUSR1); RemoteDesktop is only for the refused
drive path. Known limit: the AppImage is
built on Ubuntu 24.04 and needs glibc 2.39 or later, so Ubuntu 22.04 does not
start it (public #1899; fixes in review).

## Not implemented yet

- No overlay drawing on screen (macOS only for now).
- No microphone, audio or push-to-talk in the Linux client.
- Headless client only: no GUI, tray icon or task history (Mac app only).
