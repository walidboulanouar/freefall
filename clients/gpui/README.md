# Freefall Linux Native UI (GPUI 0.3.0)

Linux-only native desktop interface and overlay built with **upstream GPUI `0.3.0`** + `gpui_platform 0.3.0` (`features = ["wayland"]`) in Rust, engineered for **1:1 visual, behavioral, and usability parity** with the macOS app (`app/Sources/FreefallApp/*` and `app/Sources/FreefallClient/*`), while preserving Linux's real-time staggered draw-on animations.

This workspace is intentionally **isolated** from `clients/Cargo.toml` and `src/freefall/` so it does not affect headless clients, Windows builds, or CI.

## Architecture & Parity

- **`draw/` (`freefall-gpui-draw`)**: pure-Rust, zero-dependency crate implementing all 14 `x-draw` commands (`box`/`highlight`, `circle`, `ellipse`, `line`, `arrow`, `stroke`, `step`, `label`, `card`, `text`, `pen`, `marker`, `erase`, `clear`, `answer`), options (`@id`, `color`, `keep`, `icon`, `width`, `speed`, `straight`), limits (24 on screen / 8 kept), `draw_secure_field`, `draw_paused`, fade timings (`fadeOut = 0.8s`), and `draw.event` emission.
- **`app/` (`freefall-gpui-app`)**:
  - **System Tray (`ksni` StatusNotifierItem)** + single-instance Unix socket (`~/.freefall/gpui-ui.sock`): renders the macOS `StatusIcon` (Drop outline + orange activity dot), left-click toggles the Popover, right-click opens `Open Freefall`, `History`, `Settings…`, `Quit Freefall`.
  - **Floating Popover Command Box (`360px`)**: `DropMark`, connection/activity status, sending disclosure line, 40 pt Ask field with mic button & shortcut keycap, Live mode switch, 4-way `Dry-run | Background | Drive | Guide` segmented control, `Answer` card (`Copy`, `Insert`, `Copy a report`), live `Now` step timeline with `Stop` capsule, `Recent` tasks, and `History / Settings / Quit` footer.
  - **Settings (`700×520`, 7 panes)**: General, Voice (microphone picker, local STT model download/remove/select, language, spoken replies test), Models (Brain WebSocket URL, provider catalog, `0600` API keys, Live provider), Safety (confirmation toggle + countdown stepper, Drive consent, pointer takeover tolerance, password manager hiding), Shortcuts (interactive key recorder), Privacy (Whole screen vs Private one-app mode, local memory viewer/clear, Linux permissions), and About (`Copy a report`, `Run onboarding again`).
  - **History (`780×520`)**: searchable `Today / Yesterday / Earlier` sidebar, full step log with proportional 6-clock breakdown bars (`See`, `Send`, `Think`, `Act`, `App`, `Check`) + amber diagonal hatch for `Waited for you`, `Replay in Dry-run`, and `Copy log`.
  - **Onboarding (`720×700`, 5 gated steps) & Standalone Disclosure (`480×250`)**: WCAG AA `ObPalette`, Altitude sky hero bands (`ShareArt`, `PermissionsArt`, interactive `Practice: Directory` stage), first-look dry-run, CLI account detection, and disclosure consent gating.
  - **Transparent Full-Screen Overlay (`Layer::Overlay`)**: dynamic Wayland `set_input_region` click-through, floating `Drop` (listening mic-reactive rings, thinking shimmer, done burst ring, error 3-cycle horizontal shake, Bezier `Flight` with ±40° tangent tilt + 12 canopy trail dots + click ripples), auto-flipping `SpeechBubble`, centered `ConfirmPill` (`0.5s` settle guard, hover pause, fail-closed timeout) / `LabelPill` with clickable Stop, and full `OverlayState` rendering with Catmull-Rom strokes, dashed card connectors, Markdown `AnswerCard`, and Linux real-time staggered draw-on animations + glowing drawing tip.
  - **Real Freefall Brain Integration**: auto-starts `python -m freefall.cli serve` with SHA-256/HMAC-SHA256 owner proof and connects over WebSocket v1 (`tungstenite`), streaming `grim` 1280px JPEG frames and `pw-record` 24 kHz PCM audio.

## Quick start (Linux Wayland)

```bash
cargo test --manifest-path clients/gpui/Cargo.toml
cargo run --manifest-path clients/gpui/Cargo.toml -p freefall-gpui-app
```

CLI / compositor keybind flags (forwarded to a running instance via `~/.freefall/gpui-ui.sock`):
- `--toggle` / `--popover` — toggle or open the 360px Command Box
- `--talk` — toggle Hold-to-Talk microphone capture
- `--settings` / `--history` / `--onboarding` / `--disclosure` — open the corresponding window
- `--stop` — emergency stop (equivalent to double-tapping `Esc`)
- `--quit` — shut down cleanly
- `--shot <popover|settings|history|onboarding|disclosure|confirm|draw|states> [--theme dark|light]` — deterministic visual preview mode

## Tested environment

- Linux Wayland (`niri`, `eDP-1` `1920×1080 @ 120.213 Hz`, `Scale: 1`, `ryoku-shell` StatusNotifierWatcher)
- `rustc 1.100.0` / `cargo 1.100.0`
- Upstream `gpui 0.3.0` / `gpui_platform 0.3.0` (`wayland`)
- `grim`, `pw-record`, `pw-play`, `pactl`, `espeak-ng`, `wtype`, writable `/dev/uinput`
