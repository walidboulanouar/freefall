//! Exact 720×700 macOS Onboarding window and 480×250 standalone Disclosure window
//! ported 1:1 from `OnboardingView.swift`, `OnboardingStyle.swift`,
//! `OnboardingAgentStep.swift`, `OnboardingVoiceStep.swift`, `OnboardingArt.swift`,
//! and `ShareView.swift` (verified against `assets/freefall-app-onboarding-light.png`).

use std::time::Duration;

use gpui::{
    Context, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::brain::speak_local_reply;
use crate::components::{
    render_canopy_switch, render_drop_mark, render_keycap, render_link_button,
    render_primary_button, render_secondary_button,
};
use crate::core_app::{AppCore, ManagedWindowKind, WindowCommand};
use crate::icons::{IconKind, icon};
use crate::popover::{delete_char_at, delete_char_before, insert_str_at_char};
use crate::state::{
    GuidePhase, LOCAL_SPEECH_MODELS, LinuxPermissions, OPENCODE_BASE_URL, OnboardingFlow,
    OnboardingStep, OnboardingTab, PROVIDERS, SpeechModelState, detect_running_apps,
    provider_by_name,
};
use crate::theme::{
    CaptureMode, InputMode, ObPalette, Palette, radius, typography, window_shadows,
};

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
enum ObField {
    None,
    ApiKey,
    Model,
    BaseUrl,
}

pub struct OnboardingWindow {
    core: Entity<AppCore>,
    focus_handle: FocusHandle,
    flow: OnboardingFlow,
    manual_open: bool,
    active_field: ObField,
    cursor_pos: usize,
    key_draft: String,
    key_saved_note: Option<String>,
    practice_phase: GuidePhase,
}

impl OnboardingWindow {
    pub fn new(core: Entity<AppCore>, start_step: Option<OnboardingStep>, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        let flow = if let Some(st) = start_step {
            OnboardingFlow::walked_to(st)
        } else {
            let core_ref = core.read(cx);
            OnboardingFlow::resume(
                core_ref.state.settings.onboarding_resume_step.as_deref(),
                core_ref.state.disclosure_accepted(),
                core_ref.state.permissions.granted_count() == 3,
            )
        };
        cx.observe(&core, |_this, _core, cx| cx.notify()).detach();
        core.update(cx, |c, cx| c.refresh_agent_accounts(cx));
        Self {
            core,
            focus_handle,
            flow,
            manual_open: false,
            active_field: ObField::None,
            cursor_pos: 0,
            key_draft: String::new(),
            key_saved_note: None,
            practice_phase: GuidePhase::Idle,
        }
    }

    fn persist_resume_step(&self, cx: &mut Context<Self>) {
        let key = self.flow.step.key().to_string();
        self.core.update(cx, |c, _cx| {
            c.state.settings.onboarding_resume_step = Some(key);
            c.state.save_settings();
        });
    }

    fn start_practice(&mut self, cx: &mut Context<Self>) {
        if self.practice_phase.running() {
            return;
        }
        self.practice_phase = GuidePhase::Asked;
        cx.notify();

        cx.spawn(async move |this, cx| {
            for phase in [
                GuidePhase::ClickField,
                GuidePhase::Typing,
                GuidePhase::PressSearch,
                GuidePhase::Done,
            ] {
                cx.background_executor()
                    .timer(Duration::from_millis(850))
                    .await;
                let ok = this
                    .update(cx, |win, cx| {
                        win.practice_phase = phase;
                        cx.notify();
                    })
                    .is_ok();
                if !ok {
                    break;
                }
            }
        })
        .detach();
    }

    fn save_key(&mut self, cx: &mut Context<Self>) {
        let trimmed = self.key_draft.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        let prov = self.core.read(cx).state.settings.provider.clone();
        if let Some(acc) = provider_by_name(&prov).key_account {
            let ok = self.core.update(cx, |c, cx| {
                let res = c.state.save_key(acc, &trimmed);
                cx.notify();
                res
            });
            if ok {
                self.key_draft.clear();
                self.cursor_pos = 0;
                self.active_field = ObField::None;
                self.key_saved_note = Some("Saved".to_string());
            }
        }
    }

    fn finish_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.core.update(cx, |c, cx| {
            c.state.settings.onboarded = true;
            c.state.settings.onboarding_resume_step = None;
            c.state.save_settings();
            c.connect(cx);
            c.queue_window_cmd(WindowCommand::Close(ManagedWindowKind::Onboarding), cx);
            c.queue_window_cmd(WindowCommand::Open(ManagedWindowKind::Popover), cx);
        });
        window.remove_window();
    }

    fn handle_key_down(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ev.keystroke.key == "escape" {
            if self.active_field != ObField::None {
                self.active_field = ObField::None;
                cx.notify();
                return;
            }
            self.core.update(cx, |c, cx| {
                c.queue_window_cmd(WindowCommand::Close(ManagedWindowKind::Onboarding), cx);
            });
            window.remove_window();
            return;
        }

        if self.active_field == ObField::None {
            return;
        }

        if ev.keystroke.modifiers.control {
            if matches!(ev.keystroke.key.as_str(), "v" | "V") {
                if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
                    let clean: String = text.chars().filter(|c| !c.is_control()).collect();
                    self.mutate_field(cx, |buf, pos| insert_str_at_char(buf, pos, &clean));
                }
                return;
            }
            if matches!(ev.keystroke.key.as_str(), "u" | "U") {
                self.mutate_field(cx, |buf, pos| {
                    buf.clear();
                    *pos = 0;
                });
                return;
            }
        }

        match ev.keystroke.key.as_str() {
            "enter" => {
                if self.active_field == ObField::ApiKey {
                    self.save_key(cx);
                } else {
                    self.active_field = ObField::None;
                    cx.notify();
                }
            }
            "backspace" => {
                self.mutate_field(cx, |buf, pos| delete_char_before(buf, pos));
            }
            "delete" => {
                self.mutate_field(cx, |buf, pos| delete_char_at(buf, *pos));
            }
            "left" => {
                if self.cursor_pos > 0 {
                    self.cursor_pos -= 1;
                    cx.notify();
                }
            }
            "right" => {
                let len = self.active_len(cx);
                if self.cursor_pos < len {
                    self.cursor_pos += 1;
                    cx.notify();
                }
            }
            _ => {
                if !ev.keystroke.modifiers.control && !ev.keystroke.modifiers.alt {
                    if let Some(ch) = ev
                        .keystroke
                        .key_char
                        .as_deref()
                        .filter(|s| !s.is_empty() && !s.chars().all(|c| c.is_control()))
                    {
                        self.mutate_field(cx, |buf, pos| insert_str_at_char(buf, pos, ch));
                    }
                }
            }
        }
    }

    fn active_len(&self, cx: &Context<Self>) -> usize {
        let s = &self.core.read(cx).state.settings;
        match self.active_field {
            ObField::ApiKey => self.key_draft.chars().count(),
            ObField::Model => s.model.chars().count(),
            ObField::BaseUrl => s.custom_base_url.chars().count(),
            ObField::None => 0,
        }
    }

    fn mutate_field(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut String, &mut usize),
    ) {
        match self.active_field {
            ObField::ApiKey => {
                f(&mut self.key_draft, &mut self.cursor_pos);
                self.key_saved_note = None;
                cx.notify();
            }
            ObField::Model => {
                let mut pos = self.cursor_pos;
                self.core.update(cx, |c, cx| {
                    f(&mut c.state.settings.model, &mut pos);
                    c.state.save_settings();
                    cx.notify();
                });
                self.cursor_pos = pos;
            }
            ObField::BaseUrl => {
                let mut pos = self.cursor_pos;
                self.core.update(cx, |c, cx| {
                    f(&mut c.state.settings.custom_base_url, &mut pos);
                    c.state.save_settings();
                    cx.notify();
                });
                self.cursor_pos = pos;
            }
            ObField::None => {}
        }
    }

    fn render_ob_input(
        &self,
        id: &'static str,
        field: ObField,
        val: &str,
        placeholder: &str,
        masked: bool,
        ob: &ObPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let focused = self.active_field == field;
        let shown = if masked && !val.is_empty() {
            "•".repeat(val.chars().count())
        } else {
            val.to_string()
        };
        let len = val.chars().count();
        let caret = self.cursor_pos.min(len);

        let body = if shown.is_empty() && !focused {
            div()
                .text_size(px(typography::BODY))
                .text_color(ob.ink2)
                .child(placeholder.to_string())
        } else if focused {
            let before: String = shown.chars().take(caret).collect();
            let after: String = shown.chars().skip(caret).collect();
            div()
                .flex()
                .flex_row()
                .items_center()
                .text_size(px(typography::BODY))
                .text_color(ob.ink)
                .child(before)
                .child(div().w(px(1.5)).h(px(15.0)).bg(ob.action))
                .child(after)
        } else {
            div()
                .text_size(px(typography::BODY))
                .text_color(ob.ink)
                .child(shown)
        };

        div()
            .id(id)
            .w_full()
            .h(px(34.0))
            .px(px(10.0))
            .rounded(px(radius::FIELD))
            .bg(ob.surface)
            .border_1()
            .border_color(if focused { ob.action } else { ob.line })
            .flex()
            .items_center()
            .overflow_hidden()
            .cursor_text()
            .on_click(cx.listener(move |this, _ev, window, cx| {
                this.active_field = field;
                this.cursor_pos = len;
                this.focus_handle.focus(window, cx);
                cx.notify();
            }))
            .child(body)
    }

    // -------------------------------------------------------------------------
    // Page 1: Agent
    // -------------------------------------------------------------------------
    fn render_agent_page(
        &self,
        palette: &Palette,
        ob: &ObPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let core = self.core.clone();
        let core_ref = core.read(cx);
        let s = core_ref.state.settings.clone();
        let accounts = core_ref.state.agent_accounts.clone();
        let first_look_active = core_ref.first_look_active;
        let first_look_status = core_ref.first_look_status.clone();
        let cur_prov = provider_by_name(&s.provider);
        let has_key = cur_prov.key_account.is_some_and(|a| core_ref.state.has_key(a));

        let c_first_look = core.clone();
        let c_recheck = core.clone();

        // First-look demo card
        let mut first_look_card = div()
            .w_full()
            .p(px(14.0))
            .rounded(px(radius::CARD))
            .bg(ob.card)
            .border_1()
            .border_color(ob.line)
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
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(typography::HEADLINE))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(ob.ink)
                                    .child("See it work first: try “scroll down”"),
                            )
                            .child(
                                div()
                                    .text_size(px(typography::CALLOUT))
                                    .text_color(ob.ink2)
                                    .child("Dry-run on this computer. No key needed and nothing moves."),
                            ),
                    )
                    .child(render_secondary_button(
                        "ob-first-look",
                        if first_look_active { "Running…" } else { "Try it" },
                        !first_look_active,
                        palette,
                        move |_w, cx| {
                            c_first_look.update(cx, |c, cx| c.run_first_look(cx));
                        },
                    )),
            );

        if let Some(status) = first_look_status {
            first_look_card = first_look_card.child(
                div()
                    .text_size(px(typography::CALLOUT))
                    .text_color(ob.ok)
                    .child(status),
            );
        }

        // Detected CLI accounts card
        let cli_defs = [
            ("codex", "ChatGPT plan (Codex CLI)", "ChatGPT plan"),
            ("claude", "Claude Code CLI", "Anthropic"),
            ("agy", "Antigravity CLI", "Gemini"),
        ];
        let mut acct_rows = div().w_full().flex().flex_col().gap(px(6.0));
        for (idx, (bin, label, prov_name)) in cli_defs.into_iter().enumerate() {
            let st = accounts.get(bin).map(String::as_str).unwrap_or("missing");
            let ready = st == "signed_in";
            let selected = s.provider.eq_ignore_ascii_case(prov_name);
            let c_pick = core.clone();
            let pname = prov_name.to_string();

            acct_rows = acct_rows.child(
                div()
                    .id(("ob-acct", idx))
                    .w_full()
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(radius::FIELD))
                    .bg(if selected { ob.card_on } else { ob.surface })
                    .border_1()
                    .border_color(if selected { ob.action } else { ob.line })
                    .cursor_pointer()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .on_click(move |_ev, _w, cx| {
                        c_pick.update(cx, |c, cx| {
                            let def = provider_by_name(&pname);
                            c.state.settings.provider = def.name.to_string();
                            c.state.settings.model = def.default_model.to_string();
                            c.state.save_settings();
                            cx.notify();
                        });
                    })
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(icon(
                                if ready {
                                    IconKind::CheckCircle
                                } else {
                                    IconKind::CircleEmpty
                                },
                                14.0,
                                if ready { ob.ok } else { ob.ink2 },
                            ))
                            .child(
                                div()
                                    .text_size(px(typography::BODY))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(ob.ink)
                                    .child(label),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(typography::CAPTION))
                            .text_color(if ready { ob.ok } else { ob.ink2 })
                            .child(match st {
                                "signed_in" => "Signed in",
                                "signed_out" => "Installed (not signed in)",
                                _ => "Not installed",
                            }),
                    ),
            );
        }

        let accounts_card = div()
            .w_full()
            .p(px(14.0))
            .rounded(px(radius::CARD))
            .bg(ob.card)
            .border_1()
            .border_color(ob.line)
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(typography::HEADLINE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ob.ink)
                            .child("Signed in on this computer"),
                    )
                    .child(render_link_button(
                        "ob-recheck-accts",
                        "Check again",
                        ob.accent_text,
                        move |_w, cx| {
                            c_recheck.update(cx, |c, cx| c.refresh_agent_accounts(cx));
                        },
                    )),
            )
            .child(acct_rows);

        // Collapsible manual configuration
        let mut manual_card = div()
            .w_full()
            .p(px(14.0))
            .rounded(px(radius::CARD))
            .bg(ob.card)
            .border_1()
            .border_color(ob.line)
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .id("ob-manual-toggle")
                    .w_full()
                    .cursor_pointer()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .on_click(cx.listener(|this, _ev, _w, cx| {
                        this.manual_open = !this.manual_open;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(typography::HEADLINE))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(ob.ink)
                                    .child("Configure manually"),
                            )
                            .child(
                                div()
                                    .text_size(px(typography::CAPTION))
                                    .text_color(if has_key { ob.ok } else { ob.ink2 })
                                    .child(if has_key {
                                        format!("{} · key ready", s.provider)
                                    } else {
                                        s.provider.clone()
                                    }),
                            ),
                    )
                    .child(icon(
                        if self.manual_open {
                            IconKind::ChevronDown
                        } else {
                            IconKind::ChevronRight
                        },
                        12.0,
                        ob.ink2,
                    )),
            );

        if self.manual_open {
            let mut pills = div().w_full().flex().flex_row().flex_wrap().gap(px(6.0));
            for (idx, p) in PROVIDERS.iter().enumerate() {
                let sel = s.provider.eq_ignore_ascii_case(p.name);
                let pname = p.name.to_string();
                let dmodel = p.default_model.to_string();
                let c_p = core.clone();
                pills = pills.child(
                    div()
                        .id(("ob-prov", idx))
                        .h(px(26.0))
                        .px(px(10.0))
                        .rounded(px(radius::BUTTON))
                        .bg(if sel { ob.card_on } else { ob.surface })
                        .border_1()
                        .border_color(if sel { ob.action } else { ob.line })
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .text_size(px(typography::CALLOUT))
                        .font_weight(if sel {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if sel { ob.accent_text } else { ob.ink })
                        .on_click(move |_ev, _w, cx| {
                            c_p.update(cx, |c, cx| {
                                c.state.settings.provider = pname.clone();
                                c.state.settings.model = dmodel.clone();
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
                                cx.notify();
                            });
                        })
                        .child(p.name),
                );
            }

            manual_card = manual_card.child(pills).child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(typography::CAPTION))
                            .text_color(ob.ink2)
                            .child("Model"),
                    )
                    .child(self.render_ob_input(
                        "ob-input-model",
                        ObField::Model,
                        &s.model,
                        cur_prov.default_model,
                        false,
                        ob,
                        cx,
                    )),
            );

            if cur_prov.vendor == "openai-compatible" {
                manual_card = manual_card.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(typography::CAPTION))
                                .text_color(ob.ink2)
                                .child("Base URL"),
                        )
                        .child(self.render_ob_input(
                            "ob-input-baseurl",
                            ObField::BaseUrl,
                            &s.custom_base_url,
                            "https://api.example.com/v1",
                            false,
                            ob,
                            cx,
                        )),
                );
            }

            if let Some(acc) = cur_prov.key_account {
                let this_save = cx.entity().clone();
                manual_card = manual_card.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(typography::CAPTION))
                                .text_color(ob.ink2)
                                .child(format!(
                                    "API key ({acc}){}",
                                    if has_key { " — Saved" } else { "" }
                                )),
                        )
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .child(div().flex_1().child(self.render_ob_input(
                                    "ob-input-key",
                                    ObField::ApiKey,
                                    &self.key_draft,
                                    "Paste API key…",
                                    true,
                                    ob,
                                    cx,
                                )))
                                .child(render_primary_button(
                                    "ob-save-key",
                                    self.key_saved_note.as_deref().unwrap_or("Save"),
                                    !self.key_draft.trim().is_empty(),
                                    palette,
                                    move |_w, cx| {
                                        this_save.update(cx, |this, cx| this.save_key(cx));
                                    },
                                )),
                        ),
                );
            }
        }

        div()
            .w_full()
            .p(px(28.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(22.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ob.ink)
                            .child("Choose your agent"),
                    )
                    .child(
                        div()
                            .text_size(px(typography::BODY))
                            .text_color(ob.ink2)
                            .child("Pick a provider you already use, paste an API key, or take a first look with no setup."),
                    ),
            )
            .child(first_look_card)
            .child(accounts_card)
            .child(manual_card)
            .child(
                div()
                    .w_full()
                    .flex()
                    .justify_center()
                    .pt(px(4.0))
                    .child({
                        let this_demo = cx.entity().clone();
                        render_link_button(
                            "ob-use-demo",
                            "Just looking? Use the Demo model",
                            ob.accent_text,
                            move |_w, cx| {
                                this_demo.update(cx, |this, cx| {
                                    this.core.update(cx, |c, cx| {
                                        c.state.settings.provider = "Demo".to_string();
                                        c.state.settings.model = "demo".to_string();
                                        c.state.save_settings();
                                        cx.notify();
                                    });
                                    let covered = this.core.read(cx).state.disclosure_accepted();
                                    let perms =
                                        this.core.read(cx).state.permissions.granted_count() == 3;
                                    this.flow.next(covered, perms);
                                    this.persist_resume_step(cx);
                                    cx.notify();
                                });
                            },
                        )
                    }),
            )
    }

    // -------------------------------------------------------------------------
    // Page 2: Share (What is sent) with Altitude Sky Band + ShareArt
    // -------------------------------------------------------------------------
    fn render_share_page(&self, ob: &ObPalette, cx: &mut Context<Self>) -> impl IntoElement {
        let core = self.core.clone();
        let state = &core.read(cx).state;
        let s = state.settings.clone();
        let recipients = state.shown_recipients();
        let disclosure = state.disclosure_text();
        let apps = state.shareable_apps.clone();
        let is_private = s.capture_mode == CaptureMode::App;

        let c_screen = core.clone();
        let c_app = core.clone();

        // Altitude sky hero band with ShareArt
        let mut recipient_chips = div().flex().flex_col().gap(px(6.0));
        if recipients.is_empty() {
            recipient_chips = recipient_chips.child(sky_chip("This computer only", ob));
        } else {
            for r in &recipients {
                recipient_chips = recipient_chips.child(sky_chip(r, ob));
            }
        }

        let sky_band = div()
            .w_full()
            .h(px(154.0))
            .bg(ob.sky_gradient())
            .px(px(36.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                // Mini desktop illustration (darkens background windows in Private mode)
                div()
                    .w(px(190.0))
                    .h(px(108.0))
                    .rounded(px(10.0))
                    .bg(if ob.is_dark {
                        gpui::rgba(0x0E1222CC)
                    } else {
                        gpui::rgba(0xFFFFFFCC)
                    })
                    .border_1()
                    .border_color(gpui::rgba(0xFFFFFF66))
                    .p(px(10.0))
                    .relative()
                    .child(
                        // Background window
                        div()
                            .w(px(96.0))
                            .h(px(62.0))
                            .rounded(px(6.0))
                            .bg(if is_private {
                                gpui::rgba(0x15171CE6).into()
                            } else {
                                ob.card
                            })
                            .border_1()
                            .border_color(ob.line)
                            .p(px(6.0))
                            .child(
                                div()
                                    .text_size(px(9.0))
                                    .text_color(if is_private {
                                        gpui::rgba(0xFFFFFF88).into()
                                    } else {
                                        ob.ink2
                                    })
                                    .child(if is_private { "Hidden" } else { "Other apps" }),
                            ),
                    )
                    .child(
                        // Front window
                        div()
                            .absolute()
                            .right(px(10.0))
                            .bottom(px(10.0))
                            .w(px(110.0))
                            .h(px(64.0))
                            .rounded(px(6.0))
                            .bg(ob.surface)
                            .border_2()
                            .border_color(ob.action)
                            .p(px(6.0))
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(9.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(ob.ink)
                                    .child(if is_private && !s.private_app.is_empty() {
                                        s.private_app.clone()
                                    } else {
                                        "Active app".to_string()
                                    }),
                            )
                            .child(div().w(px(72.0)).h(px(5.0)).rounded(px(2.0)).bg(ob.line))
                            .child(div().w(px(52.0)).h(px(5.0)).rounded(px(2.0)).bg(ob.line)),
                    ),
            )
            .child(
                // Dotted flow arrow
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().w(px(5.0)).h(px(5.0)).rounded_full().bg(ob.hero_ink.opacity(0.6)))
                    .child(div().w(px(5.0)).h(px(5.0)).rounded_full().bg(ob.hero_ink.opacity(0.8)))
                    .child(div().w(px(5.0)).h(px(5.0)).rounded_full().bg(ob.hero_ink))
                    .child(icon(IconKind::ChevronRight, 14.0, ob.hero_ink)),
            )
            .child(recipient_chips);

        let scope_section = div()
            .w_full()
            .flex()
            .flex_row()
            .gap(px(10.0))
            .child(scope_choice_card(
                "ob-scope-screen",
                "Whole screen",
                "Freefall can see and work across any visible app.",
                !is_private,
                ob,
                move |_w, cx| {
                    c_screen.update(cx, |c, cx| {
                        c.state.settings.capture_mode = CaptureMode::Screen;
                        c.state.save_settings();
                        cx.notify();
                    });
                },
            ))
            .child(scope_choice_card(
                "ob-scope-app",
                "Private mode: one app",
                "Only the app you choose is visible; everything else is hidden.",
                is_private,
                ob,
                move |_w, cx| {
                    c_app.update(cx, |c, cx| {
                        c.state.settings.capture_mode = CaptureMode::App;
                        if c.state.shareable_apps.is_empty() {
                            c.state.shareable_apps = detect_running_apps();
                        }
                        c.state.save_settings();
                        cx.notify();
                    });
                },
            ));

        let mut body = div()
            .w_full()
            .p(px(28.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .text_size(px(22.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ob.ink)
                    .child("What Freefall sends"),
            )
            .child(
                div()
                    .w_full()
                    .rounded(px(radius::CARD))
                    .bg(ob.card)
                    .overflow_hidden()
                    .flex()
                    .flex_row()
                    .child(div().w(px(4.0)).flex_shrink_0().bg(ob.action))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .p(px(14.0))
                            .text_size(px(13.5))
                            .text_color(ob.ink)
                            .line_height(px(20.0))
                            .child(disclosure),
                    ),
            )
            .child(scope_section);

        if is_private {
            let mut app_row = div().w_full().flex().flex_row().flex_wrap().gap(px(6.0));
            for (idx, a) in apps.iter().enumerate() {
                let sel = s.private_app == *a;
                let name = a.clone();
                let c_pick = core.clone();
                app_row = app_row.child(
                    div()
                        .id(("ob-priv-app", idx))
                        .h(px(26.0))
                        .px(px(10.0))
                        .rounded(px(radius::BUTTON))
                        .bg(if sel { ob.card_on } else { ob.card })
                        .border_1()
                        .border_color(if sel { ob.action } else { ob.line })
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .text_size(px(typography::CALLOUT))
                        .text_color(if sel { ob.accent_text } else { ob.ink })
                        .on_click(move |_ev, _w, cx| {
                            c_pick.update(cx, |c, cx| {
                                c.state.settings.private_app = name.clone();
                                c.state.save_settings();
                                cx.notify();
                            });
                        })
                        .child(a.clone()),
                );
            }
            body = body.child(app_row);
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .child(sky_band)
            .child(body)
    }

    // -------------------------------------------------------------------------
    // Page 3: Permissions with Altitude Sky Band + PermissionsArt
    // -------------------------------------------------------------------------
    fn render_permissions_page(
        &self,
        palette: &Palette,
        ob: &ObPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let core = self.core.clone();
        let perms = core.read(cx).state.permissions.clone();
        let c_recheck = core.clone();

        let tile = |icon_kind: IconKind, label: &'static str, granted: bool| {
            div()
                .w(px(78.0))
                .h(px(78.0))
                .rounded(px(14.0))
                .bg(ob.surface)
                .border_1()
                .border_color(if granted { ob.ok } else { ob.line })
                .relative()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .child(icon(icon_kind, 22.0, ob.ink))
                .child(
                    div()
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(ob.ink)
                        .child(label),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(6.0))
                        .right(px(6.0))
                        .child(icon(
                            if granted {
                                IconKind::CheckCircle
                            } else {
                                IconKind::CircleDashed
                            },
                            13.0,
                            if granted { ob.ok } else { ob.ink2 },
                        )),
                )
        };

        let sky_band = div()
            .w_full()
            .h(px(144.0))
            .bg(ob.sky_gradient())
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(20.0))
            .child(tile(IconKind::HandTap, "Act", perms.input_control))
            .child(tile(IconKind::ScreenRecord, "See", perms.screen_capture))
            .child(tile(IconKind::Mic, "Hear", perms.microphone));

        let rows = [
            (
                "Input control",
                "Writable /dev/uinput (uinput group) or wtype so Freefall can click and type.",
                perms.input_control,
            ),
            (
                "Screen capture",
                "Wayland screen capture via grim so Freefall can see your desktop.",
                perms.screen_capture,
            ),
            (
                "Microphone",
                "PipeWire audio input via pw-record for Hold-to-Talk and Live mode.",
                perms.microphone,
            ),
        ];

        let mut list = div().w_full().flex().flex_col().gap(px(8.0));
        for (title, desc, granted) in rows {
            list = list.child(
                div()
                    .w_full()
                    .px(px(14.0))
                    .py(px(if granted { 10.0 } else { 13.0 }))
                    .rounded(px(radius::CARD))
                    .bg(if granted { ob.card } else { ob.card_on })
                    .border_1()
                    .border_color(if granted { ob.line } else { ob.action })
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(typography::HEADLINE))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(ob.ink)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(typography::CALLOUT))
                                    .text_color(ob.ink2)
                                    .child(desc),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(5.0))
                            .child(icon(
                                if granted {
                                    IconKind::CheckCircle
                                } else {
                                    IconKind::Warning
                                },
                                14.0,
                                if granted { ob.ok } else { ob.accent_text },
                            ))
                            .child(
                                div()
                                    .text_size(px(typography::CALLOUT))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if granted { ob.ok } else { ob.accent_text })
                                    .child(if granted { "Ready" } else { "Needs setup" }),
                            ),
                    ),
            );
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .child(sky_band)
            .child(
                div()
                    .w_full()
                    .p(px(28.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(22.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(ob.ink)
                                    .child("System permissions"),
                            )
                            .child(render_secondary_button(
                                "ob-recheck-perms",
                                "Re-check",
                                true,
                                palette,
                                move |_w, cx| {
                                    c_recheck.update(cx, |c, cx| {
                                        c.state.permissions = LinuxPermissions::detect();
                                        cx.notify();
                                    });
                                },
                            )),
                    )
                    .child(list),
            )
    }

    // -------------------------------------------------------------------------
    // Page 4: Voice
    // -------------------------------------------------------------------------
    fn render_voice_page(
        &self,
        palette: &Palette,
        ob: &ObPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let core = self.core.clone();
        let state = &core.read(cx).state;
        let s = state.settings.clone();
        let speech_states = state.speech_states.clone();
        let busy = state.speech_working.is_some();

        let c_voice_on = core.clone();
        let test_rate = s.voice_rate;

        let mut models_col = div().w_full().flex().flex_col().gap(px(8.0));
        for (idx, m) in LOCAL_SPEECH_MODELS.iter().enumerate() {
            let st = speech_states
                .get(m.id)
                .cloned()
                .unwrap_or(SpeechModelState::Missing);
            let in_use = s.speech_model == m.id;
            let c_dl = core.clone();
            let c_use = core.clone();
            let mid = m.id.to_string();
            let mid2 = m.id.to_string();

            let right: gpui::AnyElement = match st {
                SpeechModelState::Ready if in_use => div()
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded_full()
                    .bg(ob.ok.opacity(0.18))
                    .text_size(px(typography::CAPTION))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ob.ok)
                    .child("In use")
                    .into_any_element(),
                SpeechModelState::Ready => render_primary_button(
                    ("ob-stt-use", idx),
                    "Use",
                    !busy,
                    palette,
                    move |_w, cx| {
                        c_use.update(cx, |c, cx| {
                            c.state.settings.speech_model = mid.clone();
                            c.state.save_settings();
                            cx.notify();
                        });
                    },
                )
                .into_any_element(),
                SpeechModelState::Downloading(pct) => div()
                    .text_size(px(typography::CAPTION))
                    .text_color(ob.accent_text)
                    .child(format!("{}%", (pct * 100.0).round() as u32))
                    .into_any_element(),
                _ => render_secondary_button(
                    ("ob-stt-dl", idx),
                    "Download",
                    !busy,
                    palette,
                    move |_w, cx| {
                        c_dl.update(cx, |c, cx| c.start_speech_install(mid2.clone(), cx));
                    },
                )
                .into_any_element(),
            };

            models_col = models_col.child(
                div()
                    .w_full()
                    .px(px(14.0))
                    .py(px(10.0))
                    .rounded(px(radius::CARD))
                    .bg(if in_use { ob.card_on } else { ob.card })
                    .border_1()
                    .border_color(if in_use { ob.action } else { ob.line })
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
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
                                            .text_size(px(typography::HEADLINE))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(ob.ink)
                                            .child(m.name),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(typography::CAPTION))
                                            .text_color(ob.ink2)
                                            .child(m.size),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(typography::CAPTION))
                                    .text_color(ob.ink2)
                                    .child(m.note),
                            ),
                    )
                    .child(right),
            );
        }

        div()
            .w_full()
            .p(px(28.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(px(20.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ob.ink)
                    .child("Hold")
                    .child(render_keycap("Ctrl", false, palette))
                    .child("+")
                    .child(render_keycap("Space", false, palette))
                    .child("to talk, in any app."),
            )
            .child(
                div()
                    .text_size(px(typography::BODY))
                    .text_color(ob.ink2)
                    .child("Choose a local speech-to-text model so your voice stays on this computer, or skip to use cloud speech."),
            )
            .child(models_col)
            .child(
                div()
                    .w_full()
                    .p(px(14.0))
                    .rounded(px(radius::CARD))
                    .bg(ob.card)
                    .border_1()
                    .border_color(ob.line)
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(typography::HEADLINE))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(ob.ink)
                                    .child("Also speak replies"),
                            )
                            .child(
                                div()
                                    .text_size(px(typography::CAPTION))
                                    .text_color(ob.ink2)
                                    .child("Read short answers aloud after tasks finish."),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .child(render_secondary_button(
                                "ob-voice-test",
                                "Play a test reply",
                                true,
                                palette,
                                move |_w, _cx| {
                                    speak_local_reply(
                                        "Freefall is ready whenever you are.",
                                        test_rate,
                                    );
                                },
                            ))
                            .child(render_canopy_switch(
                                "ob-sw-voice-on",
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
                            )),
                    ),
            )
    }

    // -------------------------------------------------------------------------
    // Page 5: Practice with interactive PracticeStage
    // -------------------------------------------------------------------------
    fn render_practice_page(
        &self,
        palette: &Palette,
        ob: &ObPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let core = self.core.clone();
        let s = core.read(cx).state.settings.clone();
        let phase = self.practice_phase;

        let (drop_x, drop_y) = match phase {
            GuidePhase::Idle | GuidePhase::Asked => (42.0_f32, 86.0_f32),
            GuidePhase::ClickField | GuidePhase::Typing => (154.0_f32, 54.0_f32),
            GuidePhase::PressSearch => (258.0_f32, 54.0_f32),
            GuidePhase::Done => (310.0_f32, 92.0_f32),
        };
        let typed = matches!(
            phase,
            GuidePhase::Typing | GuidePhase::PressSearch | GuidePhase::Done
        );
        let search_lit = phase == GuidePhase::PressSearch;
        let show_result = phase == GuidePhase::Done;

        let stage = div()
            .w_full()
            .h(px(168.0))
            .bg(ob.sky_gradient())
            .px(px(28.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(20.0))
            .child(
                // Practice: Directory mini window
                div()
                    .w(px(340.0))
                    .h(px(124.0))
                    .rounded(px(10.0))
                    .bg(ob.surface)
                    .border_1()
                    .border_color(ob.line)
                    .p(px(10.0))
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ob.ink2)
                            .child("Practice: Directory"),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .flex_1()
                                    .h(px(26.0))
                                    .px(px(8.0))
                                    .rounded(px(6.0))
                                    .bg(ob.card)
                                    .border_1()
                                    .border_color(if matches!(
                                        phase,
                                        GuidePhase::ClickField | GuidePhase::Typing
                                    ) {
                                        ob.action
                                    } else {
                                        ob.line
                                    })
                                    .flex()
                                    .items_center()
                                    .text_size(px(11.5))
                                    .text_color(if typed { ob.ink } else { ob.ink2 })
                                    .child(if typed { "Jev" } else { "Search people…" }),
                            )
                            .child(
                                div()
                                    .h(px(26.0))
                                    .px(px(10.0))
                                    .rounded(px(6.0))
                                    .bg(if search_lit { ob.action } else { ob.card })
                                    .border_1()
                                    .border_color(if search_lit { ob.action } else { ob.line })
                                    .flex()
                                    .items_center()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if search_lit { ob.action_text } else { ob.ink })
                                    .child("Search"),
                            ),
                    )
                    .child(if show_result {
                        div()
                            .w_full()
                            .px(px(8.0))
                            .py(px(6.0))
                            .rounded(px(6.0))
                            .bg(ob.card_on)
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(ob.ink)
                                    .child("Jev Lindqvist"),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(ob.ok)
                                    .child("1 result"),
                            )
                    } else {
                        div()
                            .text_size(px(10.5))
                            .text_color(ob.ink2)
                            .child("Type a name or ask Freefall to search.")
                    })
                    .child(
                        div()
                            .absolute()
                            .left(px(drop_x))
                            .top(px(drop_y))
                            .child(render_drop_mark(22.0, palette)),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ob.hero_ink)
                            .child(phase.caption()),
                    )
                    .child({
                        let this_prac = cx.entity().clone();
                        render_secondary_button(
                            "ob-practice-run",
                            if phase == GuidePhase::Done {
                                "Run again"
                            } else if phase.running() {
                                "Running…"
                            } else {
                                "Show me"
                            },
                            !phase.running(),
                            palette,
                            move |_w, cx| {
                                this_prac.update(cx, |this, cx| this.start_practice(cx));
                            },
                        )
                    }),
            );

        let c_bg = core.clone();
        let c_guide = core.clone();
        let c_mem = core.clone();

        div()
            .w_full()
            .flex()
            .flex_col()
            .child(stage)
            .child(
                div()
                    .w_full()
                    .p(px(28.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        div()
                            .text_size(px(20.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ob.ink)
                            .child("Ready to fly"),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .gap(px(10.0))
                            .child(scope_choice_card(
                                "ob-mode-bg",
                                "Background",
                                "Acts in your apps while your pointer stays put.",
                                s.mode == InputMode::Background,
                                ob,
                                move |_w, cx| {
                                    c_bg.update(cx, |c, cx| c.set_mode(InputMode::Background, cx));
                                },
                            ))
                            .child(scope_choice_card(
                                "ob-mode-guide",
                                "Guide",
                                "Points, circles and explains. You do the clicking.",
                                s.mode == InputMode::Guide,
                                ob,
                                move |_w, cx| {
                                    c_guide.update(cx, |c, cx| c.set_mode(InputMode::Guide, cx));
                                },
                            )),
                    )
                    .child(
                        div()
                            .w_full()
                            .p(px(12.0))
                            .rounded(px(radius::CARD))
                            .bg(ob.card)
                            .border_1()
                            .border_color(ob.line)
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(render_keycap("esc", false, palette))
                                    .child(render_keycap("esc", false, palette))
                                    .child(
                                        div()
                                            .text_size(px(typography::CALLOUT))
                                            .text_color(ob.ink)
                                            .child("Press Esc twice at any moment to stop everything."),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(icon(IconKind::HandRaised, 14.0, ob.accent_text))
                                    .child(
                                        div()
                                            .text_size(px(typography::CALLOUT))
                                            .text_color(ob.ink)
                                            .child("Risky actions pause with a countdown you can cancel."),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .px(px(14.0))
                            .py(px(10.0))
                            .rounded(px(radius::CARD))
                            .bg(ob.card)
                            .border_1()
                            .border_color(ob.line)
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(typography::BODY))
                                    .text_color(ob.ink)
                                    .child("Remember recent tasks on this computer"),
                            )
                            .child(render_canopy_switch(
                                "ob-sw-mem",
                                s.memory_enabled,
                                false,
                                palette,
                                move |_w, cx| {
                                    c_mem.update(cx, |c, cx| {
                                        c.state.settings.memory_enabled =
                                            !c.state.settings.memory_enabled;
                                        c.state.save_settings();
                                        cx.notify();
                                    });
                                },
                            )),
                    ),
            )
    }
}

impl Focusable for OnboardingWindow {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for OnboardingWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let appearance = self.core.read(cx).appearance(window);
        let palette = Palette::for_appearance(appearance);
        let ob = ObPalette::for_appearance(appearance);
        let step = self.flow.step;
        let active_tab = step.tab();
        let consent_covered = self.core.read(cx).state.disclosure_accepted();
        let core_close = self.core.clone();

        // Top header bar with brand + 3-tab step pill
        let mut step_pills = div()
            .px(px(4.0))
            .py(px(3.0))
            .rounded_full()
            .bg(ob.card)
            .border_1()
            .border_color(ob.line)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0));

        for tab in OnboardingTab::ALL {
            let is_active = active_tab == Some(tab);
            let is_done = active_tab.is_none_or(|cur| tab < cur);
            step_pills = step_pills.child(
                div()
                    .px(px(10.0))
                    .py(px(4.0))
                    .rounded_full()
                    .bg(if is_active {
                        ob.card_on
                    } else {
                        gpui::transparent_black()
                    })
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(5.0))
                    .child(if is_done {
                        icon(IconKind::CheckCircle, 12.0, ob.ok).into_any_element()
                    } else {
                        div()
                            .w(px(15.0))
                            .h(px(15.0))
                            .rounded_full()
                            .bg(if is_active { ob.action } else { ob.line })
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if is_active { ob.action_text } else { ob.ink })
                            .child(format!("{}", tab.number()))
                            .into_any_element()
                    })
                    .child(
                        div()
                            .text_size(px(typography::CALLOUT))
                            .font_weight(if is_active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if is_active { ob.ink } else { ob.ink2 })
                            .child(tab.name()),
                    ),
            );
        }

        let header = div()
            .w_full()
            .h(px(52.0))
            .px(px(20.0))
            .bg(ob.surface)
            .border_b_1()
            .border_color(ob.line)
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
                    .child(render_drop_mark(22.0, &palette))
                    .child(
                        div()
                            .text_size(px(typography::TITLE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ob.ink)
                            .child("Freefall"),
                    ),
            )
            .child(step_pills)
            .child(
                div()
                    .id("ob-close")
                    .w(px(22.0))
                    .h(px(22.0))
                    .rounded_full()
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_click(move |_ev, window, cx| {
                        core_close.update(cx, |c, cx| {
                            c.queue_window_cmd(
                                WindowCommand::Close(ManagedWindowKind::Onboarding),
                                cx,
                            );
                        });
                        window.remove_window();
                    })
                    .child(icon(IconKind::Xmark, 11.0, ob.ink2)),
            );

        let page_content: gpui::AnyElement = match step {
            OnboardingStep::Agent => self.render_agent_page(&palette, &ob, cx).into_any_element(),
            OnboardingStep::Share => self.render_share_page(&ob, cx).into_any_element(),
            OnboardingStep::Permissions => self
                .render_permissions_page(&palette, &ob, cx)
                .into_any_element(),
            OnboardingStep::Voice => self.render_voice_page(&palette, &ob, cx).into_any_element(),
            OnboardingStep::Practice => self
                .render_practice_page(&palette, &ob, cx)
                .into_any_element(),
        };

        let primary_label = match step {
            OnboardingStep::Share => "I understand",
            OnboardingStep::Practice => "Done",
            _ => "Continue",
        };

        let mut footer_left = div().flex().flex_row().items_center().gap(px(12.0));
        if self.flow.can_go_back() {
            let this_back = cx.entity().clone();
            footer_left = footer_left.child(render_secondary_button(
                "ob-back",
                "Back",
                true,
                &palette,
                move |_w, cx| {
                    this_back.update(cx, |this, cx| {
                        this.flow.back();
                        this.persist_resume_step(cx);
                        cx.notify();
                    });
                },
            ));
        }
        if self.flow.can_skip() {
            let this_skip = cx.entity().clone();
            footer_left = footer_left.child(render_link_button(
                "ob-skip",
                "Skip for now",
                ob.ink2,
                move |_w, cx| {
                    this_skip.update(cx, |this, cx| {
                        let covered = this.core.read(cx).state.disclosure_accepted();
                        this.flow.skip(covered);
                        this.persist_resume_step(cx);
                        cx.notify();
                    });
                },
            ));
        }

        let this_primary = cx.entity().clone();
        let footer = div()
            .w_full()
            .h(px(58.0))
            .px(px(24.0))
            .bg(ob.surface)
            .border_t_1()
            .border_color(ob.line)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(footer_left)
            .child(render_primary_button(
                "ob-primary",
                primary_label,
                step == OnboardingStep::Share || self.flow.can_continue(consent_covered),
                &palette,
                move |window, cx| {
                    this_primary.update(cx, |this, cx| {
                        if step == OnboardingStep::Share {
                            this.core.update(cx, |c, cx| c.accept_disclosure(cx));
                        }
                        if step == OnboardingStep::Practice {
                            this.finish_onboarding(window, cx);
                            return;
                        }
                        let covered = this.core.read(cx).state.disclosure_accepted();
                        let perms = this.core.read(cx).state.permissions.granted_count() == 3;
                        this.flow.next(covered, perms);
                        this.persist_resume_step(cx);
                        cx.notify();
                    });
                },
            ));

        div()
            .w_full()
            .h_full()
            .p(px(12.0))
            .bg(gpui::transparent_black())
            .child(
                div()
                    .id("onboarding-window-shell")
                    .track_focus(&self.focus_handle)
                    .on_key_down(cx.listener(Self::handle_key_down))
                    .w(px(720.0))
                    .h(px(700.0))
                    .rounded(px(radius::WINDOW))
                    .bg(ob.surface)
                    .border_1()
                    .border_color(ob.line)
                    .shadow(window_shadows())
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(header)
                    .child(
                        div()
                            .id("onboarding-scroll")
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .w_full()
                            .overflow_y_scroll()
                            .child(page_content),
                    )
                    .child(footer),
            )
    }
}

// =============================================================================
// Standalone 480×250 Disclosure Window (`ShareView.swift`)
// =============================================================================

pub struct DisclosureWindow {
    core: Entity<AppCore>,
    focus_handle: FocusHandle,
}

impl DisclosureWindow {
    pub fn new(core: Entity<AppCore>, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        cx.observe(&core, |_this, _core, cx| cx.notify()).detach();
        Self { core, focus_handle }
    }
}

impl Focusable for DisclosureWindow {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for DisclosureWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let core = self.core.clone();
        let palette = core.read(cx).palette(window);
        let state = &core.read(cx).state;
        let disclosure = state.disclosure_text();
        let new_line = state.disclosure_new_line();
        let is_private = state.settings.capture_mode == CaptureMode::App;

        let c_toggle = core.clone();
        let c_cancel = core.clone();
        let c_accept = core.clone();

        let mut card_inner = div()
            .flex_1()
            .min_w_0()
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .text_size(px(typography::BODY))
                    .text_color(palette.ink)
                    .line_height(px(18.0))
                    .child(disclosure),
            );

        if let Some(nl) = new_line {
            card_inner = card_inner.child(
                div()
                    .text_size(px(typography::CAPTION))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.hold)
                    .child(nl),
            );
        }

        let card = div()
            .w_full()
            .rounded(px(radius::CARD))
            .bg(palette.surface_sunken)
            .overflow_hidden()
            .flex()
            .flex_row()
            .child(div().w(px(4.0)).flex_shrink_0().bg(palette.canopy))
            .child(card_inner);

        div()
            .w_full()
            .h_full()
            .p(px(12.0))
            .bg(gpui::transparent_black())
            .child(
                div()
                    .id("disclosure-window-shell")
                    .track_focus(&self.focus_handle)
                    .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                        if ev.keystroke.key == "escape" {
                            this.core.update(cx, |c, cx| {
                                c.state.needs_disclosure = false;
                                c.state.wants_live = false;
                                c.queue_window_cmd(
                                    WindowCommand::Close(ManagedWindowKind::Disclosure),
                                    cx,
                                );
                            });
                            window.remove_window();
                        }
                    }))
                    .w(px(480.0))
                    .min_h(px(250.0))
                    .rounded(px(radius::WINDOW))
                    .bg(palette.surface)
                    .border_1()
                    .border_color(palette.hairline_strong)
                    .shadow(window_shadows())
                    .p(px(20.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .child(render_drop_mark(28.0, &palette))
                            .child(
                                div()
                                    .text_size(px(typography::TITLE))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.ink)
                                    .child("Before Freefall starts"),
                            ),
                    )
                    .child(card)
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(typography::CALLOUT))
                                    .text_color(palette.ink2)
                                    .child("Private mode (share one app only)"),
                            )
                            .child(render_canopy_switch(
                                "disc-private-sw",
                                is_private,
                                false,
                                &palette,
                                move |_w, cx| {
                                    c_toggle.update(cx, |c, cx| {
                                        c.state.settings.capture_mode =
                                            if c.state.settings.capture_mode == CaptureMode::App {
                                                CaptureMode::Screen
                                            } else {
                                                CaptureMode::App
                                            };
                                        c.state.save_settings();
                                        cx.notify();
                                    });
                                },
                            )),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_end()
                            .gap(px(8.0))
                            .child(render_secondary_button(
                                "disc-cancel",
                                "Cancel",
                                true,
                                &palette,
                                move |window, cx| {
                                    c_cancel.update(cx, |c, cx| {
                                        c.state.needs_disclosure = false;
                                        c.state.wants_live = false;
                                        c.queue_window_cmd(
                                            WindowCommand::Close(ManagedWindowKind::Disclosure),
                                            cx,
                                        );
                                    });
                                    window.remove_window();
                                },
                            ))
                            .child(render_primary_button(
                                "disc-accept",
                                "I understand",
                                true,
                                &palette,
                                move |window, cx| {
                                    c_accept.update(cx, |c, cx| {
                                        c.accept_disclosure(cx);
                                        c.queue_window_cmd(
                                            WindowCommand::Close(ManagedWindowKind::Disclosure),
                                            cx,
                                        );
                                    });
                                    window.remove_window();
                                },
                            )),
                    ),
            )
    }
}

fn sky_chip(label: &str, ob: &ObPalette) -> gpui::Div {
    div()
        .px(px(12.0))
        .py(px(6.0))
        .rounded_full()
        .bg(ob.surface.opacity(0.92))
        .border_1()
        .border_color(ob.line)
        .text_size(px(typography::CALLOUT))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ob.ink)
        .child(label.to_string())
}

fn scope_choice_card(
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    selected: bool,
    ob: &ObPalette,
    on_click: impl Fn(&mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex_1()
        .p(px(12.0))
        .rounded(px(radius::CARD))
        .bg(if selected { ob.card_on } else { ob.card })
        .border_1()
        .border_color(if selected { ob.action } else { ob.line })
        .cursor_pointer()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .on_click(move |_ev, w, cx| on_click(w, cx))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(typography::HEADLINE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ob.ink)
                        .child(title),
                )
                .child(icon(
                    if selected {
                        IconKind::CheckCircle
                    } else {
                        IconKind::CircleEmpty
                    },
                    14.0,
                    if selected { ob.action } else { ob.ink2 },
                )),
        )
        .child(
            div()
                .text_size(px(typography::CAPTION))
                .text_color(ob.ink2)
                .line_height(px(16.0))
                .child(subtitle),
        )
}
