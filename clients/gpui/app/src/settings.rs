//! Exact 700×520 macOS Settings window ported 1:1 from
//! `app/Sources/FreefallApp/SettingsView.swift`.
//!
//! Seven sidebar panes: General, Voice, Models, Safety, Shortcuts, Privacy, About.

use std::fs;
use std::path::PathBuf;

use gpui::{
    Context, Entity, FocusHandle, Focusable, FontWeight, Hsla, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::brain::speak_local_reply;
use crate::components::{
    render_canopy_switch, render_drop_mark, render_form_header, render_keycap,
    render_mode_segments, render_primary_button, render_secondary_button,
};
use crate::core_app::{AppCore, ManagedWindowKind, WindowCommand};
use crate::icons::{IconKind, icon};
use crate::popover::{delete_char_at, delete_char_before, insert_str_at_char};
use crate::state::{
    APP_VERSION, CLOUD_VOICES, ConnectionStatus, LOCAL_SPEECH_MODELS, LinuxPermissions,
    OPENCODE_BASE_URL, OPENCODE_VISION_MODELS, PROVIDERS, SpeechModelState, VOICE_LANGUAGES,
    detect_microphones, detect_running_apps, home_dir, provider_by_name,
};
use crate::theme::{
    AppearancePreference, CaptureMode, CursorSpeed, Palette, PointerTolerance, SpeechEngineKind,
    radius, typography, window_shadows,
};

#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash)]
pub enum SettingsPane {
    General,
    Voice,
    Models,
    Safety,
    Shortcuts,
    Privacy,
    About,
}

impl SettingsPane {
    pub const ALL: [Self; 7] = [
        Self::General,
        Self::Voice,
        Self::Models,
        Self::Safety,
        Self::Shortcuts,
        Self::Privacy,
        Self::About,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Voice => "Voice",
            Self::Models => "Models",
            Self::Safety => "Safety",
            Self::Shortcuts => "Shortcuts",
            Self::Privacy => "Privacy",
            Self::About => "About",
        }
    }

    pub fn icon(self) -> IconKind {
        match self {
            Self::General => IconKind::Gear,
            Self::Voice => IconKind::Mic,
            Self::Models => IconKind::Cpu,
            Self::Safety => IconKind::Shield,
            Self::Shortcuts => IconKind::Command,
            Self::Privacy => IconKind::Lock,
            Self::About => IconKind::Info,
        }
    }

    pub fn badge_color(self, p: &Palette) -> Hsla {
        match self {
            Self::General => p.ink2,
            Self::Voice => p.canopy,
            Self::Models => p.sky,
            Self::Safety => p.hold,
            Self::Shortcuts => p.ink2,
            Self::Privacy => p.landed,
            Self::About => p.ink2,
        }
    }
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
enum ActiveField {
    None,
    BrainUrl,
    Model,
    BaseUrl,
    ApiKey,
    LiveProvider,
    RecordTalkShortcut,
    RecordOpenShortcut,
    RecordStopShortcut,
}

pub struct SettingsWindow {
    core: Entity<AppCore>,
    focus_handle: FocusHandle,
    pane: SettingsPane,
    active_field: ActiveField,
    cursor_pos: usize,
    key_draft: String,
    key_status: Option<String>,
    report_copied: bool,
}

impl SettingsWindow {
    pub fn new(core: Entity<AppCore>, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        cx.observe(&core, |_this, _core, cx| cx.notify()).detach();
        Self {
            core,
            focus_handle,
            pane: SettingsPane::General,
            active_field: ActiveField::None,
            cursor_pos: 0,
            key_draft: String::new(),
            key_status: None,
            report_copied: false,
        }
    }

    pub fn with_pane(mut self, pane: SettingsPane) -> Self {
        self.pane = pane;
        self
    }

    fn select_field(&mut self, field: ActiveField, current_len: usize, cx: &mut Context<Self>) {
        self.active_field = field;
        self.cursor_pos = current_len;
        cx.notify();
    }

    fn format_keystroke(ev: &KeyDownEvent) -> Option<String> {
        let key = ev.keystroke.key.as_str();
        if matches!(
            key,
            "control" | "shift" | "alt" | "platform" | "super" | "meta" | "escape"
        ) {
            return None;
        }
        let mut parts = Vec::new();
        if ev.keystroke.modifiers.control {
            parts.push("Ctrl");
        }
        if ev.keystroke.modifiers.alt {
            parts.push("Alt");
        }
        if ev.keystroke.modifiers.shift {
            parts.push("Shift");
        }
        if ev.keystroke.modifiers.platform {
            parts.push("Super");
        }
        let nice_key = match key {
            "space" => "Space".to_string(),
            "enter" => "Return".to_string(),
            "tab" => "Tab".to_string(),
            "backspace" => "Backspace".to_string(),
            other => {
                let mut chars = other.chars();
                match chars.next() {
                    Some(c) => format!("{}{}", c.to_ascii_uppercase(), chars.as_str()),
                    None => return None,
                }
            }
        };
        if parts.is_empty() && nice_key.len() == 1 {
            // Require at least one modifier for single-letter global shortcuts
            return None;
        }
        parts.push(&nice_key);
        Some(parts.join("+"))
    }

    fn handle_key_down(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ev.keystroke.key == "escape" {
            if self.active_field != ActiveField::None {
                self.active_field = ActiveField::None;
                cx.notify();
                return;
            }
            self.core.update(cx, |c, cx| {
                c.queue_window_cmd(WindowCommand::Close(ManagedWindowKind::Settings), cx);
            });
            window.remove_window();
            return;
        }

        // Shortcut recording modes
        match self.active_field {
            ActiveField::RecordTalkShortcut
            | ActiveField::RecordOpenShortcut
            | ActiveField::RecordStopShortcut => {
                if let Some(combo) = Self::format_keystroke(ev) {
                    let target = self.active_field;
                    self.active_field = ActiveField::None;
                    self.core.update(cx, |c, cx| {
                        match target {
                            ActiveField::RecordTalkShortcut => c.state.settings.talk_shortcut = combo,
                            ActiveField::RecordOpenShortcut => {
                                c.state.settings.open_shortcut = Some(combo)
                            }
                            ActiveField::RecordStopShortcut => {
                                c.state.settings.stop_shortcut = Some(combo)
                            }
                            _ => {}
                        }
                        c.state.save_settings();
                        cx.notify();
                    });
                }
                return;
            }
            ActiveField::None => return,
            _ => {}
        }

        // Editable text field handling
        if ev.keystroke.modifiers.control {
            if matches!(ev.keystroke.key.as_str(), "v" | "V") {
                if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
                    let clean: String = text.chars().filter(|c| !c.is_control()).collect();
                    self.mutate_active_text(cx, |buf, pos| {
                        insert_str_at_char(buf, pos, &clean);
                    });
                }
                return;
            }
            if matches!(ev.keystroke.key.as_str(), "u" | "U") {
                self.mutate_active_text(cx, |buf, pos| {
                    buf.clear();
                    *pos = 0;
                });
                return;
            }
        }

        match ev.keystroke.key.as_str() {
            "enter" => {
                if self.active_field == ActiveField::ApiKey {
                    self.save_api_key(cx);
                } else {
                    self.active_field = ActiveField::None;
                    self.core.update(cx, |c, cx| {
                        c.state.save_settings();
                        c.reconnect_if_running(cx);
                    });
                }
            }
            "backspace" => {
                self.mutate_active_text(cx, |buf, pos| {
                    delete_char_before(buf, pos);
                });
            }
            "delete" => {
                self.mutate_active_text(cx, |buf, pos| {
                    delete_char_at(buf, *pos);
                });
            }
            "left" => {
                if self.cursor_pos > 0 {
                    self.cursor_pos -= 1;
                    cx.notify();
                }
            }
            "right" => {
                let len = self.active_text_len(cx);
                if self.cursor_pos < len {
                    self.cursor_pos += 1;
                    cx.notify();
                }
            }
            "home" => {
                self.cursor_pos = 0;
                cx.notify();
            }
            "end" => {
                self.cursor_pos = self.active_text_len(cx);
                cx.notify();
            }
            _ => {
                if !ev.keystroke.modifiers.control && !ev.keystroke.modifiers.alt {
                    let ch = ev
                        .keystroke
                        .key_char
                        .as_deref()
                        .filter(|s| !s.is_empty() && !s.chars().all(|c| c.is_control()));
                    if let Some(text) = ch {
                        self.mutate_active_text(cx, |buf, pos| {
                            insert_str_at_char(buf, pos, text);
                        });
                    }
                }
            }
        }
    }

    fn active_text_len(&self, cx: &Context<Self>) -> usize {
        let s = &self.core.read(cx).state.settings;
        match self.active_field {
            ActiveField::BrainUrl => s.brain_url.chars().count(),
            ActiveField::Model => s.model.chars().count(),
            ActiveField::BaseUrl => s.custom_base_url.chars().count(),
            ActiveField::ApiKey => self.key_draft.chars().count(),
            ActiveField::LiveProvider => s.live_provider.chars().count(),
            _ => 0,
        }
    }

    fn mutate_active_text(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut String, &mut usize),
    ) {
        match self.active_field {
            ActiveField::ApiKey => {
                f(&mut self.key_draft, &mut self.cursor_pos);
                self.key_status = None;
                cx.notify();
            }
            ActiveField::BrainUrl => {
                let mut pos = self.cursor_pos;
                self.core.update(cx, |c, cx| {
                    f(&mut c.state.settings.brain_url, &mut pos);
                    c.state.save_settings();
                    cx.notify();
                });
                self.cursor_pos = pos;
            }
            ActiveField::Model => {
                let mut pos = self.cursor_pos;
                self.core.update(cx, |c, cx| {
                    f(&mut c.state.settings.model, &mut pos);
                    c.state.save_settings();
                    cx.notify();
                });
                self.cursor_pos = pos;
            }
            ActiveField::BaseUrl => {
                let mut pos = self.cursor_pos;
                self.core.update(cx, |c, cx| {
                    f(&mut c.state.settings.custom_base_url, &mut pos);
                    c.state.save_settings();
                    cx.notify();
                });
                self.cursor_pos = pos;
            }
            ActiveField::LiveProvider => {
                let mut pos = self.cursor_pos;
                self.core.update(cx, |c, cx| {
                    f(&mut c.state.settings.live_provider, &mut pos);
                    c.state.save_settings();
                    cx.notify();
                });
                self.cursor_pos = pos;
            }
            _ => {}
        }
    }

    fn save_api_key(&mut self, cx: &mut Context<Self>) {
        let draft = self.key_draft.trim().to_string();
        if draft.is_empty() {
            return;
        }
        let prov_name = self.core.read(cx).state.settings.provider.clone();
        if let Some(acc) = provider_by_name(&prov_name).key_account {
            let saved = self.core.update(cx, |c, cx| {
                let ok = c.state.save_key(acc, &draft);
                if ok {
                    c.reconnect_if_running(cx);
                }
                cx.notify();
                ok
            });
            if saved {
                self.key_draft.clear();
                self.cursor_pos = 0;
                self.active_field = ActiveField::None;
                self.key_status = Some("Saved".to_string());
            } else {
                self.key_status = Some("Could not save key".to_string());
            }
        }
    }

    fn render_input_box(
        &self,
        id: &'static str,
        field: ActiveField,
        value: &str,
        placeholder: &str,
        masked: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let focused = self.active_field == field;
        let display = if masked && !value.is_empty() {
            "•".repeat(value.chars().count())
        } else {
            value.to_string()
        };
        let char_len = value.chars().count();
        let caret = self.cursor_pos.min(char_len);

        let content = if display.is_empty() && !focused {
            div()
                .text_size(px(typography::BODY))
                .text_color(palette.ink3)
                .child(placeholder.to_string())
        } else if focused {
            let before: String = display.chars().take(caret).collect();
            let after: String = display.chars().skip(caret).collect();
            div()
                .flex()
                .flex_row()
                .items_center()
                .text_size(px(typography::BODY))
                .text_color(palette.ink)
                .child(before)
                .child(div().w(px(1.5)).h(px(15.0)).bg(palette.canopy))
                .child(after)
        } else {
            div()
                .text_size(px(typography::BODY))
                .text_color(palette.ink)
                .child(display)
        };

        div()
            .id(id)
            .w_full()
            .h(px(32.0))
            .px(px(10.0))
            .rounded(px(radius::FIELD))
            .bg(palette.surface_sunken)
            .border_1()
            .border_color(if focused {
                palette.canopy
            } else {
                palette.hairline_strong
            })
            .flex()
            .items_center()
            .overflow_hidden()
            .cursor_text()
            .on_click(cx.listener(move |this, _ev, window, cx| {
                this.select_field(field, char_len, cx);
                this.focus_handle.focus(window, cx);
            }))
            .child(content)
    }

    fn render_general_pane(&self, palette: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let core = self.core.clone();
        let s = core.read(cx).state.settings.clone();

        let c_mode = core.clone();
        let c_app_sys = core.clone();
        let c_app_light = core.clone();
        let c_app_dark = core.clone();
        let c_buddy = core.clone();
        let c_follow = core.clone();
        let c_draw = core.clone();
        let c_draw_vis = core.clone();
        let c_login = core.clone();
        let c_autostart = core.clone();

        let mode_card = settings_card(
            palette,
            vec![
                render_mode_segments(
                    "settings-mode",
                    s.mode,
                    s.drive_consent,
                    palette,
                    move |m, _w, cx| {
                        c_mode.update(cx, |c, cx| c.set_mode(m, cx));
                    },
                )
                .into_any_element(),
                div()
                    .text_size(px(typography::CALLOUT))
                    .text_color(palette.ink2)
                    .child(s.mode.note())
                    .into_any_element(),
                if !s.drive_consent {
                    div()
                        .text_size(px(typography::CAPTION))
                        .text_color(palette.ink3)
                        .child("Drive mode can be unlocked in Safety.")
                        .into_any_element()
                } else {
                    div().into_any_element()
                },
            ],
        );

        let appearance_seg = render_segmented_row(
            "settings-appearance",
            &[
                ("System", s.appearance == AppearancePreference::System),
                ("Light", s.appearance == AppearancePreference::Light),
                ("Dark", s.appearance == AppearancePreference::Dark),
            ],
            palette,
            move |idx, _w, cx| {
                let target = match idx {
                    0 => {
                        let c = c_app_sys.clone();
                        c.update(cx, |core, cx| {
                            core.state.settings.appearance = AppearancePreference::System;
                            core.state.save_settings();
                            cx.notify();
                        });
                        return;
                    }
                    1 => {
                        let c = c_app_light.clone();
                        c.update(cx, |core, cx| {
                            core.state.settings.appearance = AppearancePreference::Light;
                            core.state.save_settings();
                            cx.notify();
                        });
                        return;
                    }
                    _ => AppearancePreference::Dark,
                };
                c_app_dark.update(cx, |core, cx| {
                    core.state.settings.appearance = target;
                    core.state.save_settings();
                    cx.notify();
                });
            },
        );

        let speed_idx = if s.speed < 0.25 {
            0
        } else if s.speed > 0.75 {
            2
        } else {
            1
        };
        let c_speed = core.clone();
        let pace_seg = render_segmented_row(
            "settings-pace",
            &[
                ("Careful", speed_idx == 0),
                ("Balanced", speed_idx == 1),
                ("Fast", speed_idx == 2),
            ],
            palette,
            move |idx, _w, cx| {
                let v = match idx {
                    0 => 0.0,
                    2 => 1.0,
                    _ => 0.5,
                };
                c_speed.update(cx, |c, cx| {
                    c.state.settings.speed = v;
                    c.state.save_settings();
                    cx.notify();
                });
            },
        );

        let c_cspeed = core.clone();
        let cursor_seg = render_segmented_row(
            "settings-cursor-speed",
            &[
                ("Slow", s.cursor_speed == CursorSpeed::Slow),
                ("Normal", s.cursor_speed == CursorSpeed::Normal),
                ("Fast", s.cursor_speed == CursorSpeed::Fast),
            ],
            palette,
            move |idx, _w, cx| {
                let sp = CursorSpeed::ALL[idx.min(2)];
                c_cspeed.update(cx, |c, cx| {
                    c.state.settings.cursor_speed = sp;
                    c.state.save_settings();
                    cx.notify();
                });
            },
        );

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(settings_section("Mode", mode_card, palette))
            .child(settings_section(
                "Appearance",
                settings_card(
                    palette,
                    vec![
                        settings_row(
                            "Theme",
                            Some("Matches your desktop appearance by default."),
                            div()
                                .w(px(195.0))
                                .flex_shrink_0()
                                .child(appearance_seg)
                                .into_any_element(),
                            palette,
                        )
                        .into_any_element(),
                    ],
                ),
                palette,
            ))
            .child(settings_section(
                "Companion",
                settings_card(
                    palette,
                    vec![
                        settings_row(
                            "Show the Drop",
                            Some("Floating status indicator and speech bubble."),
                            render_canopy_switch(
                                "sw-show-buddy",
                                s.show_buddy,
                                false,
                                palette,
                                move |_w, cx| {
                                    c_buddy.update(cx, |c, cx| {
                                        c.state.settings.show_buddy = !c.state.settings.show_buddy;
                                        c.buddy.visible = c.state.settings.show_buddy;
                                        c.state.save_settings();
                                        cx.notify();
                                    });
                                },
                            )
                            .into_any_element(),
                            palette,
                        )
                        .into_any_element(),
                        hairline_sep(palette).into_any_element(),
                        settings_row(
                            "Follow my pointer",
                            Some("The Drop rests near your cursor while idle."),
                            render_canopy_switch(
                                "sw-follow-cursor",
                                s.follow_cursor,
                                !s.show_buddy,
                                palette,
                                move |_w, cx| {
                                    c_follow.update(cx, |c, cx| {
                                        c.state.settings.follow_cursor =
                                            !c.state.settings.follow_cursor;
                                        c.buddy.follow_pointer = c.state.settings.follow_cursor;
                                        c.state.save_settings();
                                        cx.notify();
                                    });
                                },
                            )
                            .into_any_element(),
                            palette,
                        )
                        .into_any_element(),
                        hairline_sep(palette).into_any_element(),
                        settings_row(
                            "Drop flight speed",
                            None,
                            div().w(px(190.0)).child(cursor_seg).into_any_element(),
                            palette,
                        )
                        .into_any_element(),
                        hairline_sep(palette).into_any_element(),
                        settings_row(
                            "Draw on screen",
                            Some("Allow arrows, circles, highlights and answer cards."),
                            render_canopy_switch(
                                "sw-drawing-on",
                                s.drawing_on,
                                false,
                                palette,
                                move |_w, cx| {
                                    c_draw.update(cx, |c, cx| {
                                        c.state.settings.drawing_on = !c.state.settings.drawing_on;
                                        c.draw_board.set_paused(!c.state.settings.drawing_on);
                                        c.state.save_settings();
                                        cx.notify();
                                    });
                                },
                            )
                            .into_any_element(),
                            palette,
                        )
                        .into_any_element(),
                        hairline_sep(palette).into_any_element(),
                        settings_row(
                            "Let model see drawings",
                            Some("Include overlay marks in captured screenshots."),
                            render_canopy_switch(
                                "sw-drawings-visible",
                                s.drawings_visible,
                                !s.drawing_on,
                                palette,
                                move |_w, cx| {
                                    c_draw_vis.update(cx, |c, cx| {
                                        c.state.settings.drawings_visible =
                                            !c.state.settings.drawings_visible;
                                        c.state.save_settings();
                                        c.reconnect_if_running(cx);
                                    });
                                },
                            )
                            .into_any_element(),
                            palette,
                        )
                        .into_any_element(),
                    ],
                ),
                palette,
            ))
            .child(settings_section(
                "Pace",
                settings_card(
                    palette,
                    vec![
                        settings_row(
                            "Action pace",
                            Some("Careful pauses longer between steps; Fast runs immediately."),
                            div().w(px(210.0)).child(pace_seg).into_any_element(),
                            palette,
                        )
                        .into_any_element(),
                    ],
                ),
                palette,
            ))
            .child(settings_section(
                "Startup",
                settings_card(
                    palette,
                    vec![
                        settings_row(
                            "Start Freefall when I log in",
                            Some("Writes an XDG autostart desktop entry."),
                            render_canopy_switch(
                                "sw-login",
                                s.launch_at_login,
                                false,
                                palette,
                                move |_w, cx| {
                                    c_login.update(cx, |c, cx| {
                                        let next = !c.state.settings.launch_at_login;
                                        c.state.settings.launch_at_login = next;
                                        sync_xdg_autostart(next);
                                        c.state.save_settings();
                                        cx.notify();
                                    });
                                },
                            )
                            .into_any_element(),
                            palette,
                        )
                        .into_any_element(),
                        hairline_sep(palette).into_any_element(),
                        settings_row(
                            "Start the brain automatically",
                            Some("Launches the local Freefall brain when needed."),
                            render_canopy_switch(
                                "sw-autostart-brain",
                                s.auto_start_brain,
                                false,
                                palette,
                                move |_w, cx| {
                                    c_autostart.update(cx, |c, cx| {
                                        c.state.settings.auto_start_brain =
                                            !c.state.settings.auto_start_brain;
                                        c.state.save_settings();
                                        cx.notify();
                                    });
                                },
                            )
                            .into_any_element(),
                            palette,
                        )
                        .into_any_element(),
                    ],
                ),
                palette,
            ))
    }

    fn render_voice_pane(&self, palette: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let core = self.core.clone();
        let state = &core.read(cx).state;
        let s = state.settings.clone();
        let mics = state.microphones.clone();
        let speech_states = state.speech_states.clone();
        let working = state.speech_working.clone();

        // Microphone rows
        let c_mic_refresh = core.clone();
        let c_mic_def = core.clone();
        let mut mic_items: Vec<gpui::AnyElement> = vec![
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .id("mic-default")
                        .cursor_pointer()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .on_click(move |_ev, _w, cx| {
                            c_mic_def.update(cx, |c, cx| {
                                c.state.settings.microphone_uid = None;
                                c.state.save_settings();
                                cx.notify();
                            });
                        })
                        .child(radio_dot(s.microphone_uid.is_none(), palette))
                        .child(
                            div()
                                .text_size(px(typography::BODY))
                                .text_color(palette.ink)
                                .child("System default"),
                        ),
                )
                .child(render_secondary_button(
                    "mic-refresh",
                    "Refresh",
                    true,
                    palette,
                    move |_w, cx| {
                        c_mic_refresh.update(cx, |c, cx| {
                            c.state.microphones = detect_microphones();
                            cx.notify();
                        });
                    },
                ))
                .into_any_element(),
        ];

        for (idx, (uid, friendly)) in mics.iter().enumerate() {
            let selected = s.microphone_uid.as_deref() == Some(uid.as_str());
            let uid_c = uid.clone();
            let c_pick = core.clone();
            mic_items.push(hairline_sep(palette).into_any_element());
            mic_items.push(
                div()
                    .id(("mic-row", idx))
                    .w_full()
                    .cursor_pointer()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .on_click(move |_ev, _w, cx| {
                        c_pick.update(cx, |c, cx| {
                            c.state.settings.microphone_uid = Some(uid_c.clone());
                            c.state.save_settings();
                            cx.notify();
                        });
                    })
                    .child(radio_dot(selected, palette))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(typography::BODY))
                            .text_color(palette.ink)
                            .truncate()
                            .child(friendly.clone()),
                    )
                    .into_any_element(),
            );
        }

        // Speech-to-text local models
        let c_voice_local = core.clone();
        let mut stt_items: Vec<gpui::AnyElement> = vec![
            settings_row(
                "Keep voice on this computer",
                Some("Never send microphone audio to cloud speech providers."),
                render_canopy_switch(
                    "sw-voice-local",
                    s.voice_local,
                    false,
                    palette,
                    move |_w, cx| {
                        c_voice_local.update(cx, |c, cx| {
                            c.state.settings.voice_local = !c.state.settings.voice_local;
                            if c.state.settings.voice_local && c.state.live {
                                c.set_live(false, cx);
                            }
                            c.state.save_settings();
                            c.reconnect_if_running(cx);
                        });
                    },
                )
                .into_any_element(),
                palette,
            )
            .into_any_element(),
        ];

        for (idx, m) in LOCAL_SPEECH_MODELS.iter().enumerate() {
            stt_items.push(hairline_sep(palette).into_any_element());
            let st = speech_states
                .get(m.id)
                .cloned()
                .unwrap_or(SpeechModelState::Missing);
            let in_use = s.speech_model == m.id;
            let busy = working.is_some();

            let c_use = core.clone();
            let c_dl = core.clone();
            let c_rm = core.clone();
            let mid = m.id.to_string();
            let mid2 = m.id.to_string();
            let mid3 = m.id.to_string();

            let right_ctrl: gpui::AnyElement = match &st {
                SpeechModelState::Ready if in_use => div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .px(px(8.0))
                            .py(px(3.0))
                            .rounded_full()
                            .bg(palette.landed.opacity(0.16))
                            .text_size(px(typography::CAPTION))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.landed)
                            .child("In use"),
                    )
                    .child(render_secondary_button(
                        ("stt-rm", idx),
                        "Remove",
                        !busy,
                        palette,
                        move |_w, cx| {
                            c_rm.update(cx, |c, cx| c.start_speech_remove(mid3.clone(), cx));
                        },
                    ))
                    .into_any_element(),
                SpeechModelState::Ready => div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(render_primary_button(
                        ("stt-use", idx),
                        "Use",
                        !busy,
                        palette,
                        move |_w, cx| {
                            c_use.update(cx, |c, cx| {
                                c.state.settings.speech_model = mid.clone();
                                c.state.save_settings();
                                c.reconnect_if_running(cx);
                            });
                        },
                    ))
                    .child(render_secondary_button(
                        ("stt-rm2", idx),
                        "Remove",
                        !busy,
                        palette,
                        move |_w, cx| {
                            c_rm.update(cx, |c, cx| c.start_speech_remove(mid3.clone(), cx));
                        },
                    ))
                    .into_any_element(),
                SpeechModelState::Downloading(pct) => div()
                    .w(px(110.0))
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .w_full()
                            .h(px(5.0))
                            .rounded_full()
                            .bg(palette.surface_sunken)
                            .child(
                                div()
                                    .h_full()
                                    .w(px(110.0 * pct.clamp(0.05, 1.0)))
                                    .rounded_full()
                                    .bg(palette.canopy),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(palette.ink2)
                            .child(format!("Downloading {}%", (*pct * 100.0).round() as u32)),
                    )
                    .into_any_element(),
                SpeechModelState::Checking => div()
                    .text_size(px(typography::CAPTION))
                    .text_color(palette.ink3)
                    .child("Checking…")
                    .into_any_element(),
                SpeechModelState::Unavailable => div()
                    .text_size(px(typography::CAPTION))
                    .text_color(palette.ink3)
                    .child("Unavailable")
                    .into_any_element(),
                SpeechModelState::Missing | SpeechModelState::Failed(_) => render_secondary_button(
                    ("stt-dl", idx),
                    "Download",
                    !busy,
                    palette,
                    move |_w, cx| {
                        c_dl.update(cx, |c, cx| c.start_speech_install(mid2.clone(), cx));
                    },
                )
                .into_any_element(),
            };

            let mut left = div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(typography::BODY))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.ink)
                                .child(m.name),
                        )
                        .child(
                            div()
                                .text_size(px(typography::CAPTION))
                                .text_color(palette.ink3)
                                .child(m.size),
                        ),
                )
                .child(
                    div()
                        .text_size(px(typography::CAPTION))
                        .text_color(palette.ink2)
                        .child(m.note),
                );

            if let SpeechModelState::Failed(err) = &st {
                left = left.child(
                    div()
                        .text_size(px(typography::CAPTION))
                        .text_color(palette.cutaway)
                        .child(err.clone()),
                );
            }

            stt_items.push(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(left)
                    .child(right_ctrl)
                    .into_any_element(),
            );
        }

        // Language chips
        let mut lang_grid = div().w_full().flex().flex_row().flex_wrap().gap(px(6.0));
        for (idx, (code, label)) in VOICE_LANGUAGES.iter().enumerate() {
            let active = s.voice_language == *code;
            let code_s = (*code).to_string();
            let c_lang = core.clone();
            lang_grid = lang_grid.child(choice_pill(
                ("lang", idx),
                label,
                active,
                palette,
                move |_w, cx| {
                    c_lang.update(cx, |c, cx| {
                        c.state.settings.voice_language = code_s.clone();
                        c.state.save_settings();
                        c.reconnect_if_running(cx);
                    });
                },
            ));
        }

        // Spoken replies section
        let c_voice_on = core.clone();
        let c_eng = core.clone();
        let c_rate = core.clone();
        let test_rate = s.voice_rate;
        let rate_idx = if s.voice_rate < 0.35 {
            0
        } else if s.voice_rate > 0.65 {
            2
        } else {
            1
        };

        let mut spoken_items: Vec<gpui::AnyElement> = vec![
            settings_row(
                "Speak replies aloud",
                Some("Read answers and confirmations out loud."),
                render_canopy_switch(
                    "sw-voice-on",
                    s.voice_on,
                    false,
                    palette,
                    move |_w, cx| {
                        c_voice_on.update(cx, |c, cx| {
                            c.state.settings.voice_on = !c.state.settings.voice_on;
                            c.state.save_settings();
                            cx.notify();
                        });
                    },
                )
                .into_any_element(),
                palette,
            )
            .into_any_element(),
            hairline_sep(palette).into_any_element(),
            settings_row(
                "Voice engine",
                None,
                div()
                    .w(px(240.0))
                    .child(render_segmented_row(
                        "settings-voice-engine",
                        &[
                            ("On this computer", s.voice_engine == SpeechEngineKind::System),
                            ("OpenAI (cloud)", s.voice_engine == SpeechEngineKind::Openai),
                        ],
                        palette,
                        move |idx, _w, cx| {
                            let eng = if idx == 0 {
                                SpeechEngineKind::System
                            } else {
                                SpeechEngineKind::Openai
                            };
                            c_eng.update(cx, |c, cx| {
                                c.state.settings.voice_engine = eng;
                                c.state.save_settings();
                                cx.notify();
                            });
                        },
                    ))
                    .into_any_element(),
                palette,
            )
            .into_any_element(),
        ];

        if s.voice_engine == SpeechEngineKind::Openai {
            let mut voice_pills = div().w_full().flex().flex_row().flex_wrap().gap(px(6.0));
            for (idx, vname) in CLOUD_VOICES.iter().enumerate() {
                let active = s.voice_name == *vname
                    || (s.voice_name.is_empty() && *vname == "alloy");
                let vn = (*vname).to_string();
                let c_vn = core.clone();
                voice_pills = voice_pills.child(choice_pill(
                    ("cvoice", idx),
                    vname,
                    active,
                    palette,
                    move |_w, cx| {
                        c_vn.update(cx, |c, cx| {
                            c.state.settings.voice_name = vn.clone();
                            c.state.save_settings();
                            cx.notify();
                        });
                    },
                ));
            }
            spoken_items.push(hairline_sep(palette).into_any_element());
            spoken_items.push(voice_pills.into_any_element());
        }

        spoken_items.push(hairline_sep(palette).into_any_element());
        spoken_items.push(
            settings_row(
                "Speaking rate",
                None,
                div()
                    .w(px(200.0))
                    .child(render_segmented_row(
                        "settings-voice-rate",
                        &[
                            ("Slower", rate_idx == 0),
                            ("Normal", rate_idx == 1),
                            ("Faster", rate_idx == 2),
                        ],
                        palette,
                        move |idx, _w, cx| {
                            let r = match idx {
                                0 => 0.25,
                                2 => 0.85,
                                _ => 0.5,
                            };
                            c_rate.update(cx, |c, cx| {
                                c.state.settings.voice_rate = r;
                                c.state.save_settings();
                                cx.notify();
                            });
                        },
                    ))
                    .into_any_element(),
                palette,
            )
            .into_any_element(),
        );
        spoken_items.push(hairline_sep(palette).into_any_element());
        spoken_items.push(
            div()
                .w_full()
                .flex()
                .flex_row()
                .justify_end()
                .child(render_secondary_button(
                    "voice-test",
                    "Play a test reply",
                    true,
                    palette,
                    move |_w, _cx| {
                        speak_local_reply("Freefall is ready whenever you are.", test_rate);
                    },
                ))
                .into_any_element(),
        );

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(settings_section(
                "Microphone",
                settings_card(palette, mic_items),
                palette,
            ))
            .child(settings_section(
                "Speech to text",
                settings_card(palette, stt_items),
                palette,
            ))
            .child(settings_section(
                "Language",
                settings_card(palette, vec![lang_grid.into_any_element()]),
                palette,
            ))
            .child(settings_section(
                "Spoken replies",
                settings_card(palette, spoken_items),
                palette,
            ))
    }

    fn render_models_pane(&self, palette: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let core = self.core.clone();
        let state = &core.read(cx).state;
        let s = state.settings.clone();
        let status = state.status.clone();
        let brain_note = state.brain_note.clone();
        let cur_prov = provider_by_name(&s.provider);
        let has_key = cur_prov.key_account.is_some_and(|a| state.has_key(a));

        let (dot_col, status_label) = match &status {
            ConnectionStatus::Connected => (palette.landed, "Connected"),
            ConnectionStatus::Connecting => (palette.hold, "Connecting…"),
            ConnectionStatus::Unreachable(_) => (palette.cutaway, "Unreachable"),
            ConnectionStatus::Off => (palette.ink3, "Off"),
        };

        let c_retry = core.clone();
        let mut brain_items = vec![
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().w(px(8.0)).h(px(8.0)).rounded_full().bg(dot_col))
                        .child(
                            div()
                                .text_size(px(typography::BODY))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.ink)
                                .child(status_label),
                        ),
                )
                .child(render_secondary_button(
                    "brain-retry",
                    if status == ConnectionStatus::Connected {
                        "Reconnect"
                    } else {
                        "Connect"
                    },
                    true,
                    palette,
                    move |_w, cx| {
                        c_retry.update(cx, |c, cx| c.connect(cx));
                    },
                ))
                .into_any_element(),
            hairline_sep(palette).into_any_element(),
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(5.0))
                .child(
                    div()
                        .text_size(px(typography::CAPTION))
                        .text_color(palette.ink2)
                        .child("Brain WebSocket URL"),
                )
                .child(self.render_input_box(
                    "input-brain-url",
                    ActiveField::BrainUrl,
                    &s.brain_url,
                    "ws://127.0.0.1:8765/v1/session",
                    false,
                    palette,
                    cx,
                ))
                .into_any_element(),
        ];

        if let Some(note) = brain_note {
            brain_items.push(
                div()
                    .text_size(px(typography::CAPTION))
                    .text_color(palette.ink2)
                    .child(note)
                    .into_any_element(),
            );
        }

        // Provider pills
        let mut prov_pills = div().w_full().flex().flex_row().flex_wrap().gap(px(6.0));
        for (idx, p) in PROVIDERS.iter().enumerate() {
            let active = s.provider.eq_ignore_ascii_case(p.name);
            let pname = p.name.to_string();
            let def_model = p.default_model.to_string();
            let c_prov = core.clone();
            prov_pills = prov_pills.child(choice_pill(
                ("prov", idx),
                p.name,
                active,
                palette,
                move |_w, cx| {
                    c_prov.update(cx, |c, cx| {
                        c.state.settings.provider = pname.clone();
                        c.state.settings.model = def_model.clone();
                        if pname.eq_ignore_ascii_case("OpenCode")
                            && !c
                                .state
                                .settings
                                .custom_base_url
                                .to_ascii_lowercase()
                                .contains("opencode.ai")
                        {
                            c.state.settings.custom_base_url = OPENCODE_BASE_URL.to_string();
                        }
                        c.state.save_settings();
                        c.reconnect_if_running(cx);
                    });
                },
            ));
        }

        let mut model_items: Vec<gpui::AnyElement> = vec![
            prov_pills.into_any_element(),
            hairline_sep(palette).into_any_element(),
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(5.0))
                .child(
                    div()
                        .text_size(px(typography::CAPTION))
                        .text_color(palette.ink2)
                        .child("Model"),
                )
                .child(self.render_input_box(
                    "input-model",
                    ActiveField::Model,
                    &s.model,
                    cur_prov.default_model,
                    false,
                    palette,
                    cx,
                ))
                .child(
                    div()
                        .text_size(px(typography::CAPTION))
                        .text_color(palette.ink3)
                        .child(cur_prov.key_hint),
                )
                .into_any_element(),
        ];

        if s.provider.eq_ignore_ascii_case("OpenCode") {
            let mut oc_pills = div().w_full().flex().flex_row().flex_wrap().gap(px(6.0));
            for (idx, (mid, label)) in OPENCODE_VISION_MODELS.iter().enumerate() {
                let selected = s.model.eq_ignore_ascii_case(mid);
                let model_id = (*mid).to_string();
                let c_mod = core.clone();
                oc_pills = oc_pills.child(choice_pill(
                    ("oc-mod", idx),
                    label,
                    selected,
                    palette,
                    move |_w, cx| {
                        c_mod.update(cx, |c, cx| {
                            c.state.settings.model = model_id.clone();
                            c.state.save_settings();
                            c.reconnect_if_running(cx);
                        });
                    },
                ));
            }
            model_items.push(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(
                        div()
                            .text_size(px(typography::CAPTION))
                            .text_color(palette.ink2)
                            .child("Verified OpenCode vision models"),
                    )
                    .child(oc_pills)
                    .into_any_element(),
            );
        }

        if cur_prov.vendor == "openai-compatible" {
            model_items.push(hairline_sep(palette).into_any_element());
            model_items.push(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(
                        div()
                            .text_size(px(typography::CAPTION))
                            .text_color(palette.ink2)
                            .child("Base URL"),
                    )
                    .child(self.render_input_box(
                        "input-base-url",
                        ActiveField::BaseUrl,
                        &s.custom_base_url,
                        "https://api.example.com/v1",
                        false,
                        palette,
                        cx,
                    ))
                    .into_any_element(),
            );
        }

        if let Some(acc) = cur_prov.key_account {
            let can_save = !self.key_draft.trim().is_empty();
            let this_save = cx.entity().clone();
            model_items.push(hairline_sep(palette).into_any_element());
            model_items.push(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(typography::CAPTION))
                                    .text_color(palette.ink2)
                                    .child(format!("API key ({acc})")),
                            )
                            .child(if has_key {
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(icon(IconKind::CheckCircle, 12.0, palette.landed))
                                    .child(
                                        div()
                                            .text_size(px(typography::CAPTION))
                                            .text_color(palette.landed)
                                            .child(
                                                self.key_status
                                                    .clone()
                                                    .unwrap_or_else(|| "Saved".to_string()),
                                            ),
                                    )
                            } else {
                                div()
                                    .text_size(px(typography::CAPTION))
                                    .text_color(palette.hold)
                                    .child("Not set")
                            }),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(div().flex_1().child(self.render_input_box(
                                "input-api-key",
                                ActiveField::ApiKey,
                                &self.key_draft,
                                if has_key {
                                    "Paste a new key to replace…"
                                } else {
                                    "Paste API key…"
                                },
                                true,
                                palette,
                                cx,
                            )))
                            .child(render_primary_button(
                                "btn-save-key",
                                if has_key { "Replace" } else { "Save" },
                                can_save,
                                palette,
                                move |_w, cx| {
                                    this_save.update(cx, |this, cx| this.save_api_key(cx));
                                },
                            )),
                    )
                    .into_any_element(),
            );
        }

        // Live mode provider
        let live_card = settings_card(
            palette,
            vec![
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(
                        div()
                            .text_size(px(typography::CAPTION))
                            .text_color(palette.ink2)
                            .child("Live session provider"),
                    )
                    .child(self.render_input_box(
                        "input-live-prov",
                        ActiveField::LiveProvider,
                        &s.live_provider,
                        "gemini-live:gemini-live-1",
                        false,
                        palette,
                        cx,
                    ))
                    .into_any_element(),
            ],
        );

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(settings_section(
                "Brain connection",
                settings_card(palette, brain_items),
                palette,
            ))
            .child(settings_section(
                "Provider & Model",
                settings_card(palette, model_items),
                palette,
            ))
            .child(settings_section("Live mode", live_card, palette))
    }

    fn render_safety_pane(&self, palette: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let core = self.core.clone();
        let s = core.read(cx).state.settings.clone();

        let c_confirm = core.clone();
        let c_dec = core.clone();
        let c_inc = core.clone();
        let c_drive = core.clone();
        let c_tol = core.clone();
        let c_pw = core.clone();
        let c_see_ff = core.clone();

        let stepper = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(render_secondary_button(
                "cd-dec",
                "−",
                s.countdown > 1,
                palette,
                move |_w, cx| {
                    c_dec.update(cx, |c, cx| {
                        c.state.settings.countdown = c.state.settings.countdown.saturating_sub(1).max(1);
                        c.state.save_settings();
                        c.push_brain_settings();
                        cx.notify();
                    });
                },
            ))
            .child(
                div()
                    .w(px(36.0))
                    .text_center()
                    .text_size(px(typography::BODY))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.ink)
                    .child(format!("{} s", s.countdown)),
            )
            .child(render_secondary_button(
                "cd-inc",
                "+",
                s.countdown < 15,
                palette,
                move |_w, cx| {
                    c_inc.update(cx, |c, cx| {
                        c.state.settings.countdown = (c.state.settings.countdown + 1).min(15);
                        c.state.save_settings();
                        c.push_brain_settings();
                        cx.notify();
                    });
                },
            ));

        let tol_seg = render_segmented_row(
            "settings-tol",
            &[
                ("Careful", s.pointer_tolerance == PointerTolerance::Careful),
                ("Standard", s.pointer_tolerance == PointerTolerance::Standard),
                ("Loose", s.pointer_tolerance == PointerTolerance::Loose),
            ],
            palette,
            move |idx, _w, cx| {
                let t = PointerTolerance::ALL[idx.min(2)];
                c_tol.update(cx, |c, cx| {
                    c.state.settings.pointer_tolerance = t;
                    c.state.save_settings();
                    cx.notify();
                });
            },
        );

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(settings_section(
                "Confirmations",
                settings_card(
                    palette,
                    vec![
                        settings_row(
                            "Confirm risky actions",
                            Some("Pause before sending emails, deleting files or submitting forms."),
                            render_canopy_switch(
                                "sw-confirm",
                                s.confirm_risky,
                                false,
                                palette,
                                move |_w, cx| {
                                    c_confirm.update(cx, |c, cx| {
                                        c.state.settings.confirm_risky =
                                            !c.state.settings.confirm_risky;
                                        c.state.save_settings();
                                        c.reconnect_if_running(cx);
                                    });
                                },
                            )
                            .into_any_element(),
                            palette,
                        )
                        .into_any_element(),
                        hairline_sep(palette).into_any_element(),
                        settings_row(
                            "Countdown",
                            Some("Time to cancel before a confirmed action times out safely."),
                            stepper.into_any_element(),
                            palette,
                        )
                        .into_any_element(),
                    ],
                ),
                palette,
            ))
            .child(settings_section(
                "Drive mode",
                settings_card(
                    palette,
                    vec![
                        settings_row(
                            "Allow Drive mode",
                            Some("Lets Freefall use your real mouse and keyboard."),
                            render_canopy_switch(
                                "sw-drive-consent",
                                s.drive_consent,
                                false,
                                palette,
                                move |_w, cx| {
                                    c_drive.update(cx, |c, cx| {
                                        let next = !c.state.settings.drive_consent;
                                        c.state.set_drive_consent(next);
                                        c.reconnect_if_running(cx);
                                    });
                                },
                            )
                            .into_any_element(),
                            palette,
                        )
                        .into_any_element(),
                        hairline_sep(palette).into_any_element(),
                        settings_row(
                            "Pointer takeover",
                            Some(s.pointer_tolerance.note()),
                            div().w(px(210.0)).child(tol_seg).into_any_element(),
                            palette,
                        )
                        .into_any_element(),
                    ],
                ),
                palette,
            ))
            .child(settings_section(
                "Visibility",
                settings_card(
                    palette,
                    vec![
                        settings_row(
                            "Hide password managers",
                            Some("Black out password vaults from frames sent to models."),
                            render_canopy_switch(
                                "sw-hide-pw",
                                s.hide_password_managers,
                                false,
                                palette,
                                move |_w, cx| {
                                    c_pw.update(cx, |c, cx| {
                                        c.state.settings.hide_password_managers =
                                            !c.state.settings.hide_password_managers;
                                        c.state.save_settings();
                                        cx.notify();
                                    });
                                },
                            )
                            .into_any_element(),
                            palette,
                        )
                        .into_any_element(),
                        hairline_sep(palette).into_any_element(),
                        settings_row(
                            "Let model see Freefall windows",
                            Some("Keep off so the model focuses on your apps."),
                            render_canopy_switch(
                                "sw-see-ff",
                                s.let_model_see_freefall,
                                false,
                                palette,
                                move |_w, cx| {
                                    c_see_ff.update(cx, |c, cx| {
                                        c.state.settings.let_model_see_freefall =
                                            !c.state.settings.let_model_see_freefall;
                                        c.state.save_settings();
                                        cx.notify();
                                    });
                                },
                            )
                            .into_any_element(),
                            palette,
                        )
                        .into_any_element(),
                    ],
                ),
                palette,
            ))
    }

    fn render_shortcuts_pane(&self, palette: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let core = self.core.clone();
        let s = core.read(cx).state.settings.clone();
        let c_reset = core.clone();

        let talk_rec = self.active_field == ActiveField::RecordTalkShortcut;
        let open_rec = self.active_field == ActiveField::RecordOpenShortcut;
        let stop_rec = self.active_field == ActiveField::RecordStopShortcut;

        let make_recorder = |id: &'static str,
                             field: ActiveField,
                             recording: bool,
                             label: String| {
            div()
                .id(id)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _ev, window, cx| {
                    this.active_field = if this.active_field == field {
                        ActiveField::None
                    } else {
                        field
                    };
                    this.focus_handle.focus(window, cx);
                    cx.notify();
                }))
                .child(render_keycap(
                    if recording {
                        "Press keys…"
                    } else {
                        &label
                    },
                    recording,
                    palette,
                ))
        };

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(settings_section(
                "Global shortcuts",
                settings_card(
                    palette,
                    vec![
                        settings_row(
                            "Hold to talk",
                            Some("Listen while held, or click to record a new shortcut."),
                            make_recorder(
                                "rec-talk",
                                ActiveField::RecordTalkShortcut,
                                talk_rec,
                                s.talk_shortcut.clone(),
                            )
                            .into_any_element(),
                            palette,
                        )
                        .into_any_element(),
                        hairline_sep(palette).into_any_element(),
                        settings_row(
                            "Open command box",
                            Some("Toggle the Freefall popover from any app."),
                            make_recorder(
                                "rec-open",
                                ActiveField::RecordOpenShortcut,
                                open_rec,
                                s.open_shortcut
                                    .clone()
                                    .unwrap_or_else(|| "Not set".to_string()),
                            )
                            .into_any_element(),
                            palette,
                        )
                        .into_any_element(),
                        hairline_sep(palette).into_any_element(),
                        settings_row(
                            "Stop everything",
                            Some("Double-tap Esc always stops immediately."),
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .child(render_keycap("Esc Esc", false, palette))
                                .child(make_recorder(
                                    "rec-stop",
                                    ActiveField::RecordStopShortcut,
                                    stop_rec,
                                    s.stop_shortcut
                                        .clone()
                                        .unwrap_or_else(|| "+ custom".to_string()),
                                ))
                                .into_any_element(),
                            palette,
                        )
                        .into_any_element(),
                        hairline_sep(palette).into_any_element(),
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .text_size(px(typography::CAPTION))
                                    .text_color(palette.ink3)
                                    .child("Wayland compositor tip: bind `freefall-gpui --toggle` or `--talk`."),
                            )
                            .child(render_secondary_button(
                                "shortcuts-reset",
                                "Restore defaults",
                                true,
                                palette,
                                move |_w, cx| {
                                    c_reset.update(cx, |c, cx| {
                                        c.state.settings.talk_shortcut = "Ctrl+Space".to_string();
                                        c.state.settings.open_shortcut =
                                            Some("Shift+Super+Space".to_string());
                                        c.state.settings.stop_shortcut = None;
                                        c.state.save_settings();
                                        cx.notify();
                                    });
                                },
                            ))
                            .into_any_element(),
                    ],
                ),
                palette,
            ))
    }

    fn render_privacy_pane(&self, palette: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let core = self.core.clone();
        let state = &core.read(cx).state;
        let s = state.settings.clone();
        let disclosure = state.disclosure_text();
        let apps = state.shareable_apps.clone();
        let memory = state.memory.clone();
        let perms = state.permissions.clone();

        let c_cap = core.clone();
        let c_apps_refresh = core.clone();
        let c_mem_toggle = core.clone();
        let c_mem_clear = core.clone();
        let c_perms_refresh = core.clone();

        let mut share_items: Vec<gpui::AnyElement> = vec![
            div()
                .w_full()
                .rounded(px(radius::FIELD))
                .bg(palette.surface_sunken)
                .overflow_hidden()
                .flex()
                .flex_row()
                .child(div().w(px(3.5)).flex_shrink_0().bg(palette.canopy))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .p(px(10.0))
                        .text_size(px(typography::CALLOUT))
                        .text_color(palette.ink)
                        .line_height(px(17.0))
                        .child(disclosure),
                )
                .into_any_element(),
            settings_row(
                "Capture scope",
                Some("Limit Freefall to one window in Private mode."),
                div()
                    .w(px(230.0))
                    .child(render_segmented_row(
                        "settings-capture",
                        &[
                            ("Whole screen", s.capture_mode == CaptureMode::Screen),
                            ("Private: one app", s.capture_mode == CaptureMode::App),
                        ],
                        palette,
                        move |idx, _w, cx| {
                            let mode = if idx == 0 {
                                CaptureMode::Screen
                            } else {
                                CaptureMode::App
                            };
                            c_cap.update(cx, |c, cx| {
                                c.state.settings.capture_mode = mode;
                                if mode == CaptureMode::App && c.state.shareable_apps.is_empty() {
                                    c.state.shareable_apps = detect_running_apps();
                                }
                                c.state.save_settings();
                                c.reconnect_if_running(cx);
                            });
                        },
                    ))
                    .into_any_element(),
                palette,
            )
            .into_any_element(),
        ];

        if s.capture_mode == CaptureMode::App {
            let mut app_pills = div().w_full().flex().flex_row().flex_wrap().gap(px(6.0));
            for (idx, app_name) in apps.iter().enumerate() {
                let selected = s.private_app == *app_name;
                let name_c = app_name.clone();
                let c_pick = core.clone();
                app_pills = app_pills.child(choice_pill(
                    ("priv-app", idx),
                    app_name,
                    selected,
                    palette,
                    move |_w, cx| {
                        c_pick.update(cx, |c, cx| {
                            c.state.settings.private_app = name_c.clone();
                            c.state.save_settings();
                            c.reconnect_if_running(cx);
                        });
                    },
                ));
            }
            share_items.push(hairline_sep(palette).into_any_element());
            share_items.push(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(typography::CAPTION))
                                    .text_color(palette.ink2)
                                    .child(if apps.is_empty() {
                                        "No running apps detected"
                                    } else {
                                        "Choose the app to share:"
                                    }),
                            )
                            .child(render_secondary_button(
                                "priv-apps-refresh",
                                "Refresh",
                                true,
                                palette,
                                move |_w, cx| {
                                    c_apps_refresh.update(cx, |c, cx| {
                                        c.state.shareable_apps = detect_running_apps();
                                        cx.notify();
                                    });
                                },
                            )),
                    )
                    .child(app_pills)
                    .into_any_element(),
            );
        }

        let mut mem_items: Vec<gpui::AnyElement> = vec![
            settings_row(
                "Remember recent tasks",
                Some("Stored locally in ~/.freefall/memory.json (0600)."),
                render_canopy_switch(
                    "sw-memory",
                    s.memory_enabled,
                    false,
                    palette,
                    move |_w, cx| {
                        c_mem_toggle.update(cx, |c, cx| {
                            c.state.settings.memory_enabled = !c.state.settings.memory_enabled;
                            c.state.save_settings();
                            cx.notify();
                        });
                    },
                )
                .into_any_element(),
                palette,
            )
            .into_any_element(),
        ];

        if !memory.is_empty() {
            mem_items.push(hairline_sep(palette).into_any_element());
            let mut list = div().w_full().flex().flex_col().gap(px(4.0));
            for entry in memory.preferences.iter().take(4) {
                list = list.child(
                    div()
                        .text_size(px(typography::CAPTION))
                        .text_color(palette.ink2)
                        .child(format!("• Preference: {}", entry.text)),
                );
            }
            for entry in memory.tasks.iter().take(5) {
                list = list.child(
                    div()
                        .text_size(px(typography::CAPTION))
                        .text_color(palette.ink2)
                        .child(format!("• {}", entry.text)),
                );
            }
            mem_items.push(list.into_any_element());
        }

        mem_items.push(hairline_sep(palette).into_any_element());
        mem_items.push(
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(typography::CAPTION))
                        .text_color(palette.ink3)
                        .child(format!(
                            "{} preferences · {} recent tasks",
                            memory.preferences.len(),
                            memory.tasks.len()
                        )),
                )
                .child(render_secondary_button(
                    "btn-clear-mem",
                    "Clear memory",
                    !memory.is_empty(),
                    palette,
                    move |_w, cx| {
                        c_mem_clear.update(cx, |c, cx| {
                            c.state.clear_memory();
                            cx.notify();
                        });
                    },
                ))
                .into_any_element(),
        );

        let perm_row = |title: &'static str, desc: &'static str, ok: bool| {
            settings_row(
                title,
                Some(desc),
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(5.0))
                    .child(icon(
                        if ok {
                            IconKind::CheckCircle
                        } else {
                            IconKind::Warning
                        },
                        13.0,
                        if ok { palette.landed } else { palette.hold },
                    ))
                    .child(
                        div()
                            .text_size(px(typography::CAPTION))
                            .text_color(if ok { palette.landed } else { palette.hold })
                            .child(if ok { "Ready" } else { "Needs setup" }),
                    )
                    .into_any_element(),
                palette,
            )
            .into_any_element()
        };

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(settings_section(
                "What Freefall shares",
                settings_card(palette, share_items),
                palette,
            ))
            .child(settings_section(
                "Memory",
                settings_card(palette, mem_items),
                palette,
            ))
            .child(settings_section(
                "Permissions",
                settings_card(
                    palette,
                    vec![
                        perm_row(
                            "Input control",
                            "Writable /dev/uinput or wtype for typing and clicks.",
                            perms.input_control,
                        ),
                        hairline_sep(palette).into_any_element(),
                        perm_row(
                            "Screen capture",
                            "Wayland screenshot capture via grim.",
                            perms.screen_capture,
                        ),
                        hairline_sep(palette).into_any_element(),
                        perm_row(
                            "Microphone",
                            "PipeWire / PulseAudio voice capture via pw-record.",
                            perms.microphone,
                        ),
                        hairline_sep(palette).into_any_element(),
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .child(render_secondary_button(
                                "perms-recheck",
                                "Re-check",
                                true,
                                palette,
                                move |_w, cx| {
                                    c_perms_refresh.update(cx, |c, cx| {
                                        c.state.permissions = LinuxPermissions::detect();
                                        cx.notify();
                                    });
                                },
                            ))
                            .into_any_element(),
                    ],
                ),
                palette,
            ))
    }

    fn render_about_pane(&self, palette: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let core = self.core.clone();
        let c_rerun = core.clone();
        let this_copy = cx.entity().clone();
        let copied = self.report_copied;

        div()
            .w_full()
            .pt(px(20.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(14.0))
            .child(render_drop_mark(36.0, palette))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.ink)
                            .child("Freefall"),
                    )
                    .child(
                        div()
                            .text_size(px(typography::CALLOUT))
                            .text_color(palette.ink2)
                            .child(format!("Version {APP_VERSION} · Linux GPUI")),
                    ),
            )
            .child(
                div()
                    .max_w(px(360.0))
                    .text_center()
                    .text_size(px(typography::CALLOUT))
                    .text_color(palette.ink2)
                    .line_height(px(17.5))
                    .child("Voice-driven computer control and live on-screen annotations. Press Esc twice at any time to stop everything."),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(render_secondary_button(
                        "about-copy-report",
                        if copied { "Copied" } else { "Copy a report" },
                        true,
                        palette,
                        move |_w, cx| {
                            this_copy.update(cx, |this, cx| {
                                this.core.update(cx, |c, cx| c.copy_report(cx));
                                this.report_copied = true;
                                cx.notify();
                            });
                        },
                    ))
                    .child(render_secondary_button(
                        "about-onboarding",
                        "Run onboarding again",
                        true,
                        palette,
                        move |_w, cx| {
                            c_rerun.update(cx, |c, cx| {
                                c.queue_window_cmd(WindowCommand::RerunOnboarding, cx);
                            });
                        },
                    )),
            )
            .child(
                div()
                    .mt(px(16.0))
                    .w_full()
                    .child(settings_card(
                        palette,
                        vec![
                            div()
                                .text_size(px(typography::CAPTION))
                                .text_color(palette.ink3)
                                .child("Settings: ~/.config/freefall/linux-app.json")
                                .into_any_element(),
                            div()
                                .text_size(px(typography::CAPTION))
                                .text_color(palette.ink3)
                                .child("Keys (0600): ~/.config/freefall/keys.json")
                                .into_any_element(),
                            div()
                                .text_size(px(typography::CAPTION))
                                .text_color(palette.ink3)
                                .child("History: ~/.local/share/freefall/history.json")
                                .into_any_element(),
                            div()
                                .text_size(px(typography::CAPTION))
                                .text_color(palette.ink3)
                                .child("Memory: ~/.freefall/memory.json")
                                .into_any_element(),
                        ],
                    )),
            )
    }
}

impl Focusable for SettingsWindow {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.core.read(cx).palette(window);
        let current_pane = self.pane;
        let core_close = self.core.clone();

        let mut sidebar = div()
            .w(px(170.0))
            .h_full()
            .flex_shrink_0()
            .bg(palette.surface_sunken)
            .border_r_1()
            .border_color(palette.hairline)
            .p(px(10.0))
            .flex()
            .flex_col()
            .gap(px(2.0));

        for (idx, pane) in SettingsPane::ALL.into_iter().enumerate() {
            let selected = pane == current_pane;
            let badge_col = pane.badge_color(&palette);
            sidebar = sidebar.child(
                div()
                    .id(("settings-tab", idx))
                    .w_full()
                    .h(px(30.0))
                    .px(px(8.0))
                    .rounded(px(7.0))
                    .bg(if selected {
                        palette.canopy_soft
                    } else {
                        gpui::transparent_black()
                    })
                    .cursor_pointer()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(9.0))
                    .on_click(cx.listener(move |this, _ev, _w, cx| {
                        this.pane = pane;
                        this.active_field = ActiveField::None;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .w(px(20.0))
                            .h(px(20.0))
                            .rounded(px(5.0))
                            .bg(badge_col)
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .child(icon(pane.icon(), 11.0, gpui::white())),
                    )
                    .child(
                        div()
                            .text_size(px(typography::BODY))
                            .font_weight(if selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if selected {
                                palette.ink
                            } else {
                                palette.ink2
                            })
                            .child(pane.title()),
                    ),
            );
        }

        let body: gpui::AnyElement = match current_pane {
            SettingsPane::General => self.render_general_pane(&palette, cx).into_any_element(),
            SettingsPane::Voice => self.render_voice_pane(&palette, cx).into_any_element(),
            SettingsPane::Models => self.render_models_pane(&palette, cx).into_any_element(),
            SettingsPane::Safety => self.render_safety_pane(&palette, cx).into_any_element(),
            SettingsPane::Shortcuts => self.render_shortcuts_pane(&palette, cx).into_any_element(),
            SettingsPane::Privacy => self.render_privacy_pane(&palette, cx).into_any_element(),
            SettingsPane::About => self.render_about_pane(&palette, cx).into_any_element(),
        };

        let titlebar = div()
            .w_full()
            .h(px(36.0))
            .px(px(12.0))
            .bg(palette.surface_sunken)
            .border_b_1()
            .border_color(palette.hairline)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .id("settings-close")
                    .w(px(14.0))
                    .h(px(14.0))
                    .rounded_full()
                    .bg(palette.cutaway)
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_click(move |_ev, window, cx| {
                        core_close.update(cx, |c, cx| {
                            c.queue_window_cmd(
                                WindowCommand::Close(ManagedWindowKind::Settings),
                                cx,
                            );
                        });
                        window.remove_window();
                    }),
            )
            .child(
                div()
                    .text_size(px(typography::HEADLINE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.ink)
                    .child(format!("Settings — {}", current_pane.title())),
            )
            .child(div().w(px(14.0)));

        div()
            .w_full()
            .h_full()
            .p(px(12.0))
            .bg(gpui::transparent_black())
            .child(
                div()
                    .id("settings-window-shell")
                    .track_focus(&self.focus_handle)
                    .on_key_down(cx.listener(Self::handle_key_down))
                    .w(px(700.0))
                    .h(px(520.0))
                    .rounded(px(radius::WINDOW))
                    .bg(palette.surface)
                    .border_1()
                    .border_color(palette.hairline_strong)
                    .shadow(window_shadows())
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(titlebar)
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .flex()
                            .flex_row()
                            .child(sidebar)
                            .child(
                                div()
                                    .id("settings-scroll")
                                    .w(px(530.0))
                                    .min_w_0()
                                    .flex_1()
                                    .h_full()
                                    .overflow_y_scroll()
                                    .p(px(20.0))
                                    .child(body),
                            ),
                    ),
            )
    }
}

// =============================================================================
// Grouped macOS Form Helpers
// =============================================================================

fn settings_section(title: &str, content: impl IntoElement, palette: &Palette) -> gpui::Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(div().pl(px(4.0)).child(render_form_header(title, palette)))
        .child(content)
}

fn settings_card(palette: &Palette, children: Vec<gpui::AnyElement>) -> gpui::Div {
    let mut card = div()
        .w_full()
        .p(px(12.0))
        .rounded(px(radius::CARD))
        .bg(palette.surface)
        .border_1()
        .border_color(palette.hairline)
        .flex()
        .flex_col()
        .gap(px(10.0));
    for ch in children {
        card = card.child(ch);
    }
    card
}

fn settings_row(
    title: &str,
    subtitle: Option<&str>,
    control: gpui::AnyElement,
    palette: &Palette,
) -> gpui::Div {
    let mut left = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .text_size(px(typography::BODY))
                .text_color(palette.ink)
                .child(title.to_string()),
        );
    if let Some(sub) = subtitle {
        left = left.child(
            div()
                .text_size(px(typography::CAPTION))
                .text_color(palette.ink2)
                .child(sub.to_string()),
        );
    }
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(left)
        .child(div().flex_shrink_0().child(control))
}

fn hairline_sep(palette: &Palette) -> gpui::Div {
    div().w_full().h(px(1.0)).bg(palette.hairline)
}

fn radio_dot(selected: bool, palette: &Palette) -> gpui::Div {
    let mut outer = div()
        .w(px(15.0))
        .h(px(15.0))
        .rounded_full()
        .border_1()
        .border_color(if selected {
            palette.canopy
        } else {
            palette.hairline_strong
        })
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0();
    if selected {
        outer = outer.bg(palette.canopy).child(
            div()
                .w(px(6.0))
                .h(px(6.0))
                .rounded_full()
                .bg(gpui::white()),
        );
    }
    outer
}

fn choice_pill(
    id: impl Into<gpui::ElementId>,
    label: &str,
    selected: bool,
    palette: &Palette,
    on_click: impl Fn(&mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .h(px(26.0))
        .px(px(10.0))
        .rounded(px(radius::BUTTON))
        .bg(if selected {
            palette.canopy_soft
        } else {
            palette.surface_sunken
        })
        .border_1()
        .border_color(if selected {
            palette.canopy
        } else {
            palette.hairline
        })
        .cursor_pointer()
        .flex()
        .items_center()
        .text_size(px(typography::CALLOUT))
        .font_weight(if selected {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .text_color(if selected {
            palette.canopy
        } else {
            palette.ink
        })
        .on_click(move |_ev, w, cx| on_click(w, cx))
        .child(label.to_string())
}

fn render_segmented_row(
    id_prefix: &'static str,
    options: &[(&'static str, bool)],
    palette: &Palette,
    on_select: impl Fn(usize, &mut Window, &mut gpui::App) + Clone + 'static,
) -> gpui::Div {
    let mut row = div()
        .p(px(2.0))
        .rounded(px(8.0))
        .bg(palette.surface_sunken)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(2.0));
    for (idx, (label, selected)) in options.iter().enumerate() {
        let cb = on_select.clone();
        let mut seg = div()
            .id((id_prefix, idx))
            .flex_1()
            .h(px(23.0))
            .px(px(8.0))
            .rounded(px(6.0))
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(11.5))
            .font_weight(if *selected {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::NORMAL
            })
            .text_color(if *selected {
                palette.ink
            } else {
                palette.ink2
            })
            .on_click(move |_ev, w, cx| cb(idx, w, cx));
        if *selected {
            seg = seg.bg(palette.surface);
        }
        row = row.child(seg.child(*label));
    }
    row
}

fn sync_xdg_autostart(enable: bool) {
    let dir: PathBuf = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".config"))
        .join("autostart");
    let desktop_path = dir.join("freefall.desktop");
    if !enable {
        let _ = fs::remove_file(desktop_path);
        return;
    }
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "freefall-gpui".to_string());
    let _ = fs::create_dir_all(&dir);
    let content = format!(
        "[Desktop Entry]\nType=Application\nName=Freefall\nComment=Freefall voice assistant\nExec={exe}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
    );
    let _ = fs::write(desktop_path, content);
}
