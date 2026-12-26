//! Shared GPUI application model (`AppCore`) coordinating `AppState`,
//! `BuddyModel`, `OverlayState`, `BrainHandle`, `TrayHandle`, and window lifecycle
//! across the Overlay, Popover, Settings, History, Onboarding, and Disclosure windows.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use freefall_gpui_draw::OverlayState;
use gpui::{AnyWindowHandle, ClipboardItem, Context, Window};

use crate::brain::{
    BrainEvent, BrainHandle, SessionLaunchConfig, SpeechCliEvent, UiToBrain, detect_agent_accounts,
    speak_local_reply, spawn_speech_model_install, spawn_speech_model_remove,
    spawn_speech_model_status,
};
use crate::companion::{BuddyModel, GuideInk};
use crate::overlay::{RenderedDrawing, apply_scaled_draw_line, build_rendered_drawings};
use crate::state::{
    AppState, ConnectionStatus, SpeechModelState, Step, StepStatus, provider_by_name,
};
use crate::theme::{Appearance, BuddyState, CaptureMode, InputMode, Palette, hex};
use crate::tray::{TrayAction, TrayHandle, start_control_socket};

#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash)]
pub enum ManagedWindowKind {
    Popover,
    Settings,
    History,
    Onboarding,
    Disclosure,
}

/// Request from any view to open/close/toggle a macOS-parity window, processed on the main tick
/// where `App` context is available to open/focus/close `WindowHandle`s cleanly.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum WindowCommand {
    TogglePopover,
    Open(ManagedWindowKind),
    Close(ManagedWindowKind),
    RerunOnboarding,
    Quit,
}

pub struct AppCore {
    pub state: AppState,
    pub buddy: BuddyModel,
    pub draw_board: OverlayState,
    pub copied_answers: HashSet<u64>,
    pub viewport_size: (f32, f32),
    pub elapsed_secs: f64,
    pub brain: Option<BrainHandle>,
    pub tray: TrayHandle,
    pub tray_rx: Receiver<TrayAction>,
    pub speech_rx: Receiver<SpeechCliEvent>,
    pub speech_tx: mpsc::Sender<SpeechCliEvent>,
    pub accounts_rx: Option<Receiver<HashMap<String, String>>>,
    pub pending_texts: Vec<(String, bool)>,
    pub pending_window_cmds: Vec<WindowCommand>,
    pub first_look_active: bool,
    pub first_look_status: Option<String>,
    pub window_handles: HashMap<ManagedWindowKind, AnyWindowHandle>,
    pub is_shot_mode: bool,
    pub last_safety_reason: Option<String>,
    pub last_cmd_error: Option<String>,
}

impl AppCore {
    pub fn new(state: AppState, is_shot_mode: bool, cx: &mut Context<Self>) -> Self {
        let (tray_tx, tray_rx) = mpsc::channel();
        let tray = if is_shot_mode {
            TrayHandle::spawn(tray_tx.clone())
        } else {
            start_control_socket(tray_tx.clone());
            TrayHandle::spawn(tray_tx)
        };
        let (speech_tx, speech_rx) = mpsc::channel();
        let mut buddy = BuddyModel::new((1820.0, 960.0));
        buddy.visible = state.settings.show_buddy;
        buddy.follow_pointer = state.settings.follow_cursor;

        let mut draw_board = OverlayState::new();
        if !state.settings.drawing_on {
            draw_board.set_paused(true);
        }

        if !is_shot_mode {
            spawn_speech_model_status(speech_tx.clone());
        }

        let core = Self {
            state,
            buddy,
            draw_board,
            copied_answers: HashSet::new(),
            viewport_size: (1920.0, 1080.0),
            elapsed_secs: 0.0,
            brain: None,
            tray,
            tray_rx,
            speech_rx,
            speech_tx,
            accounts_rx: None,
            pending_texts: Vec::new(),
            pending_window_cmds: Vec::new(),
            first_look_active: false,
            first_look_status: None,
            window_handles: HashMap::new(),
            is_shot_mode,
            last_safety_reason: None,
            last_cmd_error: None,
        };

        // 120 Hz smart tick: only notifies GPUI views when animations, brain events,
        // tray actions, or timers actually change state.
        cx.spawn(async move |this, cx| {
            let tick = Duration::from_micros(8333); // ~120 Hz
            loop {
                cx.background_executor().timer(tick).await;
                let alive = this
                    .update(cx, |core, cx| {
                        let dt = tick.as_secs_f32();
                        core.step(dt, cx);
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        })
        .detach();

        core
    }

    pub fn appearance(&self, window: &Window) -> Appearance {
        self.state.settings.appearance.resolve(window.appearance())
    }

    pub fn palette(&self, window: &Window) -> Palette {
        Palette::for_appearance(self.appearance(window))
    }

    pub fn rendered_drawings(&self) -> Vec<RenderedDrawing> {
        build_rendered_drawings(&self.draw_board, self.elapsed_secs)
    }

    pub fn queue_window_cmd(&mut self, cmd: WindowCommand, cx: &mut Context<Self>) {
        self.pending_window_cmds.push(cmd);
        cx.notify();
    }

    fn step(&mut self, dt: f32, cx: &mut Context<Self>) {
        self.elapsed_secs += dt as f64;
        let mut dirty = false;

        // 1. Drain tray / control-socket actions
        while let Ok(action) = self.tray_rx.try_recv() {
            dirty = true;
            match action {
                TrayAction::TogglePopover => {
                    self.pending_window_cmds.push(WindowCommand::TogglePopover);
                }
                TrayAction::OpenPopover => {
                    self.pending_window_cmds
                        .push(WindowCommand::Open(ManagedWindowKind::Popover));
                }
                TrayAction::ToggleTalk => {
                    self.toggle_listening(cx);
                }
                TrayAction::OpenSettings => {
                    self.pending_window_cmds
                        .push(WindowCommand::Open(ManagedWindowKind::Settings));
                }
                TrayAction::OpenHistory => {
                    self.pending_window_cmds
                        .push(WindowCommand::Open(ManagedWindowKind::History));
                }
                TrayAction::OpenOnboarding => {
                    self.pending_window_cmds
                        .push(WindowCommand::Open(ManagedWindowKind::Onboarding));
                }
                TrayAction::StopAll => {
                    self.stop_all(cx);
                }
                TrayAction::Quit => {
                    self.pending_window_cmds.push(WindowCommand::Quit);
                }
            }
        }

        // 2. Drain speech-model CLI events
        while let Ok(ev) = self.speech_rx.try_recv() {
            dirty = true;
            match ev {
                SpeechCliEvent::Status(id, st) => {
                    let is_ready = st == SpeechModelState::Ready;
                    self.state.speech_states.insert(id.clone(), st);
                    if is_ready
                        && self.state.settings.speech_model.is_empty()
                        && !self.state.has_key("OPENAI_API_KEY")
                    {
                        self.state.settings.speech_model = id;
                        self.state.settings.voice_local = true;
                        self.state.save_settings();
                    }
                }
                SpeechCliEvent::Progress(id, p) => {
                    self.state
                        .speech_states
                        .insert(id, SpeechModelState::Downloading(p));
                }
                SpeechCliEvent::Installed(id) => {
                    self.state.speech_working = None;
                    self.state
                        .speech_states
                        .insert(id.clone(), SpeechModelState::Ready);
                    self.state.settings.speech_model = id;
                    self.state.save_settings();
                    if self.state.live {
                        self.set_live(false, cx);
                    }
                    self.reconnect_if_running(cx);
                }
                SpeechCliEvent::Removed(id) => {
                    self.state.speech_working = None;
                    self.state
                        .speech_states
                        .insert(id.clone(), SpeechModelState::Missing);
                    if self.state.settings.speech_model == id {
                        self.state.settings.speech_model.clear();
                        self.state.save_settings();
                        self.reconnect_if_running(cx);
                    }
                }
                SpeechCliEvent::Error(id, why) => {
                    self.state.speech_working = None;
                    self.state
                        .speech_states
                        .insert(id, SpeechModelState::Failed(why));
                }
            }
        }

        // 3. Drain agent CLI detection results
        if let Some(rx) = self.accounts_rx.as_ref()
            && let Ok(found) = rx.try_recv()
        {
            self.accounts_rx = None;
            self.state.agent_accounts = found;
            dirty = true;
        }

        // 4. Drain brain events
        let mut brain_events = Vec::new();
        if let Some(b) = &self.brain {
            while let Ok(ev) = b.rx.try_recv() {
                brain_events.push(ev);
            }
        }
        for ev in brain_events {
            dirty = true;
            self.handle_brain_event(ev, cx);
        }

        // 5. Advance BuddyModel & expire old drawings
        let pending_confirm_summary = self.buddy.confirm.as_ref().map(|c| c.summary.clone());
        let (buddy_dirty, timed_out) = self.buddy.advance(dt, None);
        if buddy_dirty {
            dirty = true;
        }
        if let Some((confirm_id, approved)) = timed_out {
            if !approved {
                let what = pending_confirm_summary.unwrap_or_else(|| "this action".to_string());
                self.last_safety_reason = Some(format!(
                    "Confirmation timed out for {what} — click Now before the timer ends (or adjust Confirmations in Settings > Safety)."
                ));
            }
            if let Some(b) = &self.brain {
                b.send(UiToBrain::ConfirmReply {
                    confirm_id,
                    approved,
                });
            }
        }

        // Keep drawing animations ticking while any drawing is animating in or fading out
        if !self.draw_board.drawings().is_empty() {
            let expired = self.draw_board.tick(self.elapsed_secs);
            if expired > 0 {
                dirty = true;
            }
            let anim_active = self.draw_board.drawings().iter().any(|d| {
                let age = self.elapsed_secs - d.created_at;
                let fading = d
                    .expires_at
                    .is_some_and(|exp| self.elapsed_secs >= exp - self.draw_board.fade_out_secs());
                age < 1.1 || fading
            });
            if anim_active {
                dirty = true;
            }
        }

        if dirty {
            self.refresh_tray();
            cx.notify();
        }
    }

    fn handle_brain_event(&mut self, ev: BrainEvent, cx: &mut Context<Self>) {
        match ev {
            BrainEvent::Connecting(note) => {
                self.state.status = ConnectionStatus::Connecting;
                self.state.brain_note = Some(note);
            }
            BrainEvent::Connected {
                session_id,
                provider,
                decider,
                stt,
                voice_local,
                screen_local,
            } => {
                self.state.status = ConnectionStatus::Connected;
                self.state.brain_note = None;
                self.state.brain_session = Some(session_id);
                self.state.brain_reports_voice_local = voice_local;
                self.state.brain_reports_decider = decider.clone();
                self.state.brain_reports_speech = stt.clone();
                self.state.brain_reports_screen_local = screen_local;
                self.state.brain_reports_specs =
                    [provider, decider, stt].into_iter().flatten().collect();

                if !self.first_look_active && !self.state.disclosure_accepted() {
                    self.disconnect();
                    self.state.needs_disclosure = true;
                    self.pending_window_cmds
                        .push(WindowCommand::Open(ManagedWindowKind::Disclosure));
                    return;
                }

                // Flush queued requests
                let queued = std::mem::take(&mut self.pending_texts);
                if let Some(b) = &self.brain {
                    for (text, replay) in queued {
                        b.send(UiToBrain::SendText { text, replay });
                    }
                    if self.state.live && !self.state.voice_kept_local() && !self.state.voice_stays_local() {
                        b.send(UiToBrain::SetLive {
                            on: true,
                            provider: self.state.settings.live_provider.clone(),
                            speak: self.state.settings.voice_on,
                        });
                    }
                }
            }
            BrainEvent::Disconnected(why) => {
                self.state.status = ConnectionStatus::Unreachable(why.clone());
                self.state.brain_note = Some(why.clone());
                self.state.listening = false;
                if self.state.live {
                    self.state.live = false;
                    self.state.live_detail = None;
                }
                if self.first_look_active {
                    self.first_look_active = false;
                    self.first_look_status = Some(why.clone());
                }
                self.buddy.show_error(&why);
            }
            BrainEvent::LabelUpdated { label, detail } => {
                let s = BuddyState::from_label(&label);
                self.state.label = s;
                let shown = if s == BuddyState::Working {
                    detail
                        .unwrap_or(label)
                        .chars()
                        .take(28)
                        .collect::<String>()
                } else if s == BuddyState::Idle {
                    String::new()
                } else if s == BuddyState::Listening && !(self.state.listening || self.state.live) {
                    String::new()
                } else {
                    label
                };
                let eff_state = if s == BuddyState::Listening && !(self.state.listening || self.state.live) {
                    BuddyState::Idle
                } else {
                    s
                };
                self.buddy.set_state(eff_state, Some(shown));
            }
            BrainEvent::Say(text) => {
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    self.buddy.say(trimmed);
                    self.state.answer = Some(trimmed.to_string());
                    self.state.answer_note = None;
                    self.state.answer_is_problem = false;
                    if self.state.settings.voice_on {
                        speak_local_reply(trimmed, self.state.settings.voice_rate);
                    }
                }
            }
            BrainEvent::Error { code, message } => {
                let _ = code;
                let detailed = enrich_stop_message(
                    &message,
                    self.last_cmd_error.as_deref(),
                    self.last_safety_reason.as_deref(),
                );
                self.buddy.show_error(&detailed);
                self.buddy.say(&detailed);
                self.state.answer = Some(detailed);
                self.state.answer_note = None;
                self.state.answer_is_problem = true;
            }
            BrainEvent::TaskUpdated {
                task_id,
                title,
                state,
                notes,
            } => {
                if state == "active" {
                    self.last_safety_reason = None;
                    self.last_cmd_error = None;
                }
                let notes = notes.map(|list| {
                    if state == "stopped" {
                        list.into_iter()
                            .map(|n| {
                                enrich_stop_message(
                                    &n,
                                    self.last_cmd_error.as_deref(),
                                    self.last_safety_reason.as_deref(),
                                )
                            })
                            .collect()
                    } else {
                        list
                    }
                });
                let done = state == "done" || state == "stopped";
                self.state
                    .upsert_task(&task_id, title.clone(), state.clone(), notes);
                if state == "done" && !self.first_look_active {
                    self.state.record_task_memory(&title);
                }
                if self.first_look_active && done {
                    self.first_look_active = false;
                    self.first_look_status = Some(if state == "done" {
                        "Done: “scroll down” became a scroll, with no model. Dry run, nothing moved."
                            .to_string()
                    } else {
                        "The first look stopped before it finished.".to_string()
                    });
                    if !self.state.disclosure_accepted() {
                        self.disconnect();
                    }
                }
            }
            BrainEvent::CommandExecuted {
                cmd_id,
                line,
                ok,
                via,
                error,
                waited_ms,
            } => {
                if !ok {
                    if let Some(err) = error {
                        self.last_cmd_error = Some(format!("Command `{line}` failed: {err}"));
                    }
                }
                let step = Step {
                    id: cmd_id,
                    text: Step::words_for_line(&line),
                    line,
                    status: if ok {
                        StepStatus::Done
                    } else {
                        StepStatus::Failed
                    },
                    ok,
                    via,
                    see: None,
                    send: None,
                    think: None,
                    act: None,
                    app: None,
                    check: None,
                    waited_ms,
                };
                self.state.record_step(step);
            }
            BrainEvent::SafetyVerdict {
                cmd_id: _,
                outcome,
                reason,
            } => {
                if outcome == "block" {
                    self.last_safety_reason = Some(format!("Safety blocked action: {reason}"));
                } else if outcome == "confirm" {
                    self.last_safety_reason = Some(format!("Needs confirmation: {reason}"));
                }
            }
            BrainEvent::ClockReport {
                cmd_id,
                obs,
                net,
                inf,
                disp,
                app,
                fb,
            } => {
                self.state
                    .apply_clock(&cmd_id, obs, net, inf, disp, app, fb);
            }
            BrainEvent::ConfirmRequest {
                confirm_id,
                summary,
                countdown,
            } => {
                // Stop any in-flight motion so the ConfirmPill stays rock-steady while the
                // user moves the cursor to click `Now`, and pull the Drop out of the resting
                // bottom-right corner if no coordinate action has positioned it yet.
                self.buddy.flight = None;
                self.buddy.tilt = 0.0;
                self.buddy.scale = 1.0;
                self.buddy.tip = confirm_drop_position(self.buddy.tip, self.viewport_size);
                self.buddy
                    .request_confirm(confirm_id, summary, countdown);
            }
            BrainEvent::DrawLine {
                line,
                scale_x,
                scale_y,
            } => {
                let _ = apply_scaled_draw_line(
                    &mut self.draw_board,
                    &line,
                    self.elapsed_secs,
                    scale_x,
                    scale_y,
                );
            }
            BrainEvent::InkDraw {
                shape,
                x,
                y,
                w,
                h,
                end_x,
                end_y,
                text,
                color,
            } => {
                let col = color
                    .as_deref()
                    .and_then(freefall_gpui_draw::parse_color)
                    .map(crate::overlay::rgba_to_hsla)
                    .unwrap_or_else(|| hex(0xFF6233, 1.0));
                self.buddy.ink.push(GuideInk {
                    shape,
                    x,
                    y,
                    w,
                    h,
                    end: end_x.zip(end_y),
                    text,
                    color: col,
                    remaining: 6.0,
                    fade: 0.8,
                });
                if self.buddy.ink.len() > 24 {
                    self.buddy.ink.remove(0);
                }
            }
            BrainEvent::FlyTo {
                x,
                y,
                ripple,
                hold_secs,
            } => {
                self.buddy
                    .fly_to((x, y), self.state.settings.cursor_speed, ripple, hold_secs);
            }
            BrainEvent::LiveState {
                on,
                provider,
                fps,
                error,
            } => {
                self.state.live = on;
                self.state.live_detail = error.or_else(|| {
                    provider.map(|p| {
                        let short = p.rsplit(':').next().unwrap_or(&p);
                        format!("{short} · {} fps", fps.unwrap_or(1.0).round() as u32)
                    })
                });
                if !on {
                    self.buddy.set_state(BuddyState::Idle, Some(String::new()));
                }
            }
            BrainEvent::LiveTranscript {
                role,
                text,
                is_final,
            } => {
                if role == "user" {
                    if is_final {
                        self.buddy.say(text);
                    } else {
                        self.buddy.transcript(text);
                    }
                } else {
                    self.buddy.say(text);
                }
            }
            BrainEvent::MicLevel(lv) => {
                self.buddy.raw_mic_level = lv;
            }
            BrainEvent::ClearDrawings => {
                self.draw_board.on_single_escape();
                self.buddy.clear_ink();
            }
        }
        let _ = cx;
    }

    pub fn refresh_tray(&self) {
        let active = self.state.is_menu_active();
        let title = if self.state.status == ConnectionStatus::Connected {
            self.state.menu_bar_title()
        } else {
            String::new()
        };
        let tooltip = if self.state.status == ConnectionStatus::Connected {
            format!(
                "{}. Hold {} to talk.",
                self.state.sending_text(),
                self.state.settings.talk_shortcut
            )
        } else {
            format!(
                "Freefall: hold {} to talk. Not sending anything.",
                self.state.settings.talk_shortcut
            )
        };
        self.tray.update(active, title, tooltip);
    }

    // =========================================================================
    // Actions mirroring `AppState.swift`
    // =========================================================================

    pub fn connect(&mut self, cx: &mut Context<Self>) {
        if self.is_shot_mode {
            return;
        }
        self.disconnect();
        if !self.state.disclosure_accepted() && !self.first_look_active {
            self.state.status = ConnectionStatus::Off;
            self.state.needs_disclosure = true;
            if !self.window_handles.contains_key(&ManagedWindowKind::Onboarding) {
                self.pending_window_cmds
                    .push(WindowCommand::Open(ManagedWindowKind::Disclosure));
            }
            cx.notify();
            return;
        }

        let spec = if self.first_look_active {
            "fake:demo".to_string()
        } else {
            self.state.provider_spec()
        };
        let mode = if self.first_look_active {
            InputMode::DryRun
        } else {
            self.state.effective_mode()
        };
        let keys = if self.first_look_active {
            HashMap::new()
        } else {
            self.state.keys.clone()
        };

        let cfg = SessionLaunchConfig {
            brain_url: self.state.settings.brain_url.clone(),
            auto_start_brain: self.state.settings.auto_start_brain,
            provider_name: self.state.settings.provider.clone(),
            provider_spec: spec,
            custom_base_url: self.state.settings.custom_base_url.clone(),
            keys,
            mode,
            drive_consent: self.state.settings.drive_consent,
            capture_mode: self.state.settings.capture_mode,
            target_app: (self.state.settings.capture_mode == CaptureMode::App
                && !self.state.settings.private_app.is_empty())
            .then(|| self.state.settings.private_app.clone()),
            confirmations: self.state.settings.confirm_risky,
            confirm_countdown: self.state.settings.countdown as f64,
            drawings_visible: self.state.settings.drawings_visible,
            voice_local: self.state.settings.voice_local,
            voice_language: self.state.settings.voice_language.clone(),
            speech_model: self.state.settings.speech_model.clone(),
            speak_live: self.state.settings.voice_on,
            blank_frames: self.first_look_active,
            memory_context: if self.state.settings.memory_enabled && !self.first_look_active {
                self.state.memory.context_summary()
            } else {
                String::new()
            },
            screen_w: self.viewport_size.0.round() as u32,
            screen_h: self.viewport_size.1.round() as u32,
        };

        self.state.status = ConnectionStatus::Connecting;
        self.state.brain_note = Some("Starting the brain".to_string());
        self.brain = Some(BrainHandle::start(cfg));
        cx.notify();
    }

    pub fn disconnect(&mut self) {
        if let Some(b) = self.brain.take() {
            b.close();
        }
        self.state.status = ConnectionStatus::Off;
        self.state.brain_session = None;
    }

    pub fn reconnect_if_running(&mut self, cx: &mut Context<Self>) {
        if self.brain.is_some() || self.state.status == ConnectionStatus::Connected {
            self.connect(cx);
        }
    }

    pub fn push_brain_settings(&self) {
        if let Some(b) = &self.brain {
            b.send(UiToBrain::UpdateSettings {
                confirm_countdown: self.state.settings.countdown as f64,
                speak_live: self.state.settings.voice_on,
            });
        }
    }

    pub fn ask(&mut self, text: String, replay: bool, cx: &mut Context<Self>) {
        let t = text.trim().to_string();
        if t.is_empty() {
            return;
        }
        self.state.draft.clear();
        self.last_safety_reason = None;
        self.last_cmd_error = None;
        // In Drive mode, dismiss the Popover so Wayland keyboard focus immediately returns to
        // the user's target app (e.g. browser) before `press`/`type` commands run.
        if self.state.effective_mode() == InputMode::Drive {
            self.pending_window_cmds
                .push(WindowCommand::Close(ManagedWindowKind::Popover));
        }
        if self.state.status == ConnectionStatus::Connected
            && self.state.disclosure_accepted()
            && let Some(b) = &self.brain
        {
            b.send(UiToBrain::SendText { text: t, replay });
        } else {
            self.pending_texts.push((t, replay));
            if self.state.status != ConnectionStatus::Connecting {
                self.connect(cx);
            }
        }
        cx.notify();
    }

    pub fn run_first_look(&mut self, cx: &mut Context<Self>) {
        if self.first_look_active {
            return;
        }
        self.first_look_active = true;
        self.first_look_status = Some("Starting Freefall on this computer".to_string());
        self.pending_texts.push(("scroll down".to_string(), false));
        self.connect(cx);
    }

    pub fn toggle_listening(&mut self, cx: &mut Context<Self>) {
        if self.state.listening {
            self.stop_listening(cx);
        } else {
            self.start_listening(cx);
        }
    }

    pub fn start_listening(&mut self, cx: &mut Context<Self>) {
        if self.state.listening || self.state.live {
            return;
        }
        if !self.state.disclosure_accepted() {
            self.state.needs_disclosure = true;
            self.pending_window_cmds
                .push(WindowCommand::Open(ManagedWindowKind::Disclosure));
            cx.notify();
            return;
        }
        if self.brain.is_none() || self.state.status != ConnectionStatus::Connected {
            self.connect(cx);
        }
        self.state.listening = true;
        self.buddy.set_state(BuddyState::Listening, None);
        if let Some(b) = &self.brain {
            b.send(UiToBrain::StartAudio {
                mic_uid: self.state.settings.microphone_uid.clone(),
            });
        }
        self.refresh_tray();
        cx.notify();
    }

    pub fn stop_listening(&mut self, cx: &mut Context<Self>) {
        if !self.state.listening || self.state.live {
            return;
        }
        self.state.listening = false;
        self.buddy.raw_mic_level = 0.0;
        self.buddy.set_state(BuddyState::Thinking, None);
        if let Some(b) = &self.brain {
            b.send(UiToBrain::StopAudio);
        }
        self.refresh_tray();
        cx.notify();
    }

    pub fn set_live(&mut self, on: bool, cx: &mut Context<Self>) {
        if on == self.state.live {
            return;
        }
        if !on {
            self.state.wants_live = false;
            self.state.live = false;
            self.state.live_detail = None;
            self.buddy.raw_mic_level = 0.0;
            self.buddy.set_state(BuddyState::Idle, Some(String::new()));
            if let Some(b) = &self.brain {
                b.send(UiToBrain::SetLive {
                    on: false,
                    provider: self.state.settings.live_provider.clone(),
                    speak: false,
                });
            }
            self.refresh_tray();
            cx.notify();
            return;
        }

        if self.state.voice_kept_local() || self.state.voice_stays_local() {
            let msg = "Live mode stays off while on-device speech is selected in Settings > Voice.";
            self.buddy.show_error("Live unavailable");
            self.buddy.say(msg);
            self.state.answer = Some(msg.to_string());
            self.state.answer_is_problem = true;
            cx.notify();
            return;
        }

        if !self.state.settings.consent.covers(&self.state.recipients(true)) {
            self.state.wants_live = true;
            self.state.needs_disclosure = true;
            self.pending_window_cmds
                .push(WindowCommand::Open(ManagedWindowKind::Disclosure));
            cx.notify();
            return;
        }

        if self.state.listening {
            self.stop_listening(cx);
        }
        self.state.live = true;
        self.state.live_detail = Some("Starting".to_string());
        self.buddy.set_state(BuddyState::Listening, None);
        if self.state.status == ConnectionStatus::Connected
            && let Some(b) = &self.brain
        {
            b.send(UiToBrain::StartAudio {
                mic_uid: self.state.settings.microphone_uid.clone(),
            });
            b.send(UiToBrain::SetLive {
                on: true,
                provider: self.state.settings.live_provider.clone(),
                speak: self.state.settings.voice_on,
            });
        } else if self.state.status != ConnectionStatus::Connecting {
            self.connect(cx);
        }
        self.refresh_tray();
        cx.notify();
    }

    pub fn set_mode(&mut self, mode: InputMode, cx: &mut Context<Self>) {
        if !self.state.select_mode(mode) {
            return;
        }
        if self.brain.is_some() {
            self.connect(cx);
        } else {
            cx.notify();
        }
    }

    pub fn accept_model_offer(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(offer) = self.state.model_offer() else {
            return false;
        };
        let Some(prov) = offer.provider else {
            return false;
        };
        let def = provider_by_name(&prov);
        self.state.settings.provider = def.name.to_string();
        self.state.settings.model = def.default_model.to_string();
        self.state.save_settings();
        self.connect(cx);
        true
    }

    pub fn accept_disclosure(&mut self, cx: &mut Context<Self>) {
        let wanted = self.state.needs_disclosure;
        let live_wanted = self.state.wants_live;
        let recipients = self.state.shown_recipients();
        self.state.settings.consent.accept(&recipients);
        self.state.save_settings();
        self.state.needs_disclosure = false;
        self.state.wants_live = false;
        if live_wanted {
            self.set_live(true, cx);
        } else if wanted || !self.pending_texts.is_empty() {
            self.connect(cx);
        }
        cx.notify();
    }

    pub fn stop_all(&mut self, cx: &mut Context<Self>) {
        self.pending_texts.clear();
        if self.state.listening {
            self.state.listening = false;
            if let Some(b) = &self.brain {
                b.send(UiToBrain::StopAudio);
            }
        }
        if let Some(c) = self.buddy.confirm.take()
            && let Some(b) = &self.brain
        {
            b.send(UiToBrain::ConfirmReply {
                confirm_id: c.id,
                approved: false,
            });
        }
        if let Some(b) = &self.brain {
            b.send(UiToBrain::UserStop {
                scope: "escape".to_string(),
            });
        }
        self.buddy.flight = None;
        self.buddy.clear_ink();
        self.draw_board.on_single_escape();
        self.buddy.set_state(BuddyState::Idle, Some(String::new()));
        self.refresh_tray();
        cx.notify();
    }

    pub fn clear_drawings_by_user(&mut self, cx: &mut Context<Self>) {
        let ev = self.draw_board.on_single_escape();
        self.buddy.clear_ink();
        if let Some(b) = &self.brain {
            b.send(UiToBrain::DrawEvent {
                kind: ev.kind.as_str().to_string(),
                ids: ev.ids,
                by: ev.by.as_str().to_string(),
            });
        }
        cx.notify();
    }

    pub fn dismiss_drawing(&mut self, uid: u64, cx: &mut Context<Self>) {
        let id_opt = self
            .draw_board
            .drawings()
            .iter()
            .find(|d| d.uid == uid)
            .and_then(|d| d.id.clone());
        if let Some(id) = id_opt {
            if let Some(ev) = self.draw_board.dismiss_by_id(&id)
                && let Some(b) = &self.brain
            {
                b.send(UiToBrain::DrawEvent {
                    kind: ev.kind.as_str().to_string(),
                    ids: ev.ids,
                    by: ev.by.as_str().to_string(),
                });
            }
        } else {
            // Unnamed drawing: clear if it's the only one or rebuild without it
            let remaining: Vec<_> = self
                .draw_board
                .drawings()
                .iter()
                .filter(|d| d.uid != uid)
                .cloned()
                .collect();
            self.draw_board.on_single_escape();
            for d in remaining {
                let parsed = freefall_gpui_draw::ParsedDraw {
                    command: d.command,
                    options: freefall_gpui_draw::DrawOptions {
                        id: d.id,
                        color: Some(d.color),
                        keep: d.keep,
                        icon: d.icon,
                        width: Some(d.width),
                        speed: Some(d.speed),
                        straight: d.straight,
                    },
                };
                let _ = self.draw_board.apply(parsed, d.created_at);
            }
        }
        self.copied_answers.remove(&uid);
        cx.notify();
    }

    pub fn answer_confirm(&mut self, approved: bool, cx: &mut Context<Self>) {
        let Some(c) = self.buddy.confirm.as_mut() else {
            return;
        };
        if approved {
            if !c.try_confirm() {
                return;
            }
        } else {
            c.deny();
        }
        let id = c.id.clone();
        self.buddy.confirm = None;
        if let Some(b) = &self.brain {
            b.send(UiToBrain::ConfirmReply {
                confirm_id: id,
                approved,
            });
        }
        self.buddy.set_state(
            if approved {
                BuddyState::Working
            } else {
                BuddyState::Idle
            },
            None,
        );
        cx.notify();
    }

    pub fn copy_answer(&mut self, cx: &mut Context<Self>) {
        if let Some(ans) = self.state.answer.clone() {
            cx.write_to_clipboard(ClipboardItem::new_string(ans));
            self.state.answer_note = Some("Copied".to_string());
            cx.notify();
        }
    }

    pub fn copy_report(&mut self, cx: &mut Context<Self>) {
        let report = self.state.diagnostic_report();
        cx.write_to_clipboard(ClipboardItem::new_string(report));
        self.state.answer_note = Some("Copied".to_string());
        cx.notify();
    }

    pub fn insert_answer(&mut self, cx: &mut Context<Self>) {
        let Some(ans) = self.state.answer.clone() else {
            return;
        };
        if self.state.status != ConnectionStatus::Connected {
            self.state.answer_note = Some("Not connected to the brain.".to_string());
            cx.notify();
            return;
        }
        // Close popover so keyboard focus returns to the target app, just like macOS NSApp.deactivate()
        self.pending_window_cmds
            .push(WindowCommand::Close(ManagedWindowKind::Popover));
        if let Some(b) = &self.brain {
            b.send(UiToBrain::InsertAnswer(ans));
            self.state.answer_note = Some("Inserting".to_string());
        }
        cx.notify();
    }

    pub fn start_speech_install(&mut self, id: String, cx: &mut Context<Self>) {
        if self.state.speech_working.is_some() {
            return;
        }
        self.state.speech_working = Some(id.clone());
        self.state
            .speech_states
            .insert(id.clone(), SpeechModelState::Downloading(0.0));
        spawn_speech_model_install(id, self.speech_tx.clone());
        cx.notify();
    }

    pub fn start_speech_remove(&mut self, id: String, cx: &mut Context<Self>) {
        if self.state.speech_working.is_some() {
            return;
        }
        self.state.speech_working = Some(id.clone());
        spawn_speech_model_remove(id, self.speech_tx.clone());
        cx.notify();
    }

    pub fn refresh_agent_accounts(&mut self, cx: &mut Context<Self>) {
        let (tx, rx) = mpsc::channel();
        self.accounts_rx = Some(rx);
        detect_agent_accounts(tx);
        cx.notify();
    }
}

pub fn confirm_drop_position(current_tip: (f32, f32), viewport: (f32, f32)) -> (f32, f32) {
    let (vw, vh) = (viewport.0.max(320.0), viewport.1.max(240.0));
    let near_idle_corner = current_tip.0 > vw - 220.0 && current_tip.1 > vh - 220.0;
    let off_screen =
        current_tip.0 < 16.0 || current_tip.0 > vw - 32.0 || current_tip.1 < 16.0 || current_tip.1 > vh - 32.0;
    if near_idle_corner || off_screen {
        (vw * 0.5, (vh * 0.14).clamp(72.0, 140.0))
    } else {
        current_tip
    }
}

pub fn enrich_stop_message(
    raw: &str,
    cmd_error: Option<&str>,
    safety_reason: Option<&str>,
) -> String {
    if raw.contains("command failed or denied") {
        if let Some(err) = cmd_error.filter(|s| !s.trim().is_empty()) {
            return err.to_string();
        }
        if let Some(reason) = safety_reason.filter(|s| !s.trim().is_empty()) {
            return reason.to_string();
        }
    }
    raw.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirm_drop_moves_out_of_resting_corner_and_keeps_action_target() {
        // Resting bottom-right corner gets moved to prominent upper-center
        let moved = confirm_drop_position((1820.0, 960.0), (1920.0, 1080.0));
        assert!((moved.0 - 960.0).abs() < 1.0);
        assert!(moved.1 >= 72.0 && moved.1 <= 140.0);

        // Active action target (e.g. browser URL bar click) stays right at target
        let kept = confirm_drop_position((495.0, 75.0), (1920.0, 1080.0));
        assert_eq!(kept, (495.0, 75.0));
    }

    #[test]
    fn generic_command_failed_or_denied_gets_enriched_with_real_reason() {
        assert_eq!(
            enrich_stop_message(
                "Task stopped: command failed or denied",
                Some("Command `type \"mail.google.com\\n\"` failed: wtype error"),
                Some("Confirmation timed out")
            ),
            "Command `type \"mail.google.com\\n\"` failed: wtype error"
        );
        assert_eq!(
            enrich_stop_message(
                "Task stopped: command failed or denied",
                None,
                Some("Confirmation timed out for type \"mail.google.com\\n\"")
            ),
            "Confirmation timed out for type \"mail.google.com\\n\""
        );
        assert_eq!(
            enrich_stop_message("Model call failed (HTTP 500)", None, Some("ignored")),
            "Model call failed (HTTP 500)"
        );
    }
}
