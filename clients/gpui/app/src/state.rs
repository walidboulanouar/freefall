//! App-wide state, persistence, disclosure logic, provider catalog, history
//! (with typed-text redaction), memory, onboarding state machine, and shortcuts
//! — ported 1:1 from `AppState.swift`, `Disclosure.swift`, `BrainLaunch.swift`,
//! `Onboarding.swift`, `Companion.swift`, and `Shortcuts.swift`.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::theme::{
    AppearancePreference, BuddyState, CaptureMode, CursorSpeed, InputMode, PointerTolerance,
    SpeechEngineKind,
};

pub const APP_VERSION: &str = "0.3.1";
pub const DEFAULT_BRAIN_URL: &str = "ws://127.0.0.1:8765/v1/session";
pub const DEFAULT_LIVE_PROVIDER: &str = "gemini-live:gemini-live-1";
pub const LOCAL_WHISPER_URL: &str = "http://127.0.0.1:8178/v1";
pub const OPENCODE_BASE_URL: &str = "https://opencode.ai/zen/go/v1";

pub const OPENCODE_VISION_MODELS: &[(&str, &str)] = &[
    ("claude-haiku-5-5", "Claude Haiku 5.5"),
    ("glm-5.3-flash", "GLM 5.3 Flash"),
    ("gpt-6-luna", "GPT-6 Luna"),
    ("deepseek-v4.1-flash", "DeepSeek v4.1 Flash"),
    ("qwen3.8-flash", "Qwen 3.8 Flash"),
    ("gemini-4-argon", "Gemini 4 Argon"),
];

pub fn now_epoch_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".config"));
    base.join("freefall")
}

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".local/share"));
    base.join("freefall")
}

pub fn freefall_dot_dir() -> PathBuf {
    home_dir().join(".freefall")
}

// =============================================================================
// Provider Catalog (`BrainLaunch.swift`)
// =============================================================================

#[derive(Clone, Debug)]
pub struct ProviderDef {
    pub name: &'static str,
    pub vendor: &'static str,
    pub key_account: Option<&'static str>,
    pub default_model: &'static str,
    pub key_hint: &'static str,
}

impl ProviderDef {
    pub fn scripted(&self) -> bool {
        self.vendor == "fake"
    }
}

pub const PROVIDERS: &[ProviderDef] = &[
    ProviderDef {
        name: "OpenRouter",
        vendor: "openrouter",
        key_account: Some("OPENROUTER_API_KEY"),
        default_model: "anthropic/claude-haiku-5.5",
        key_hint: "One key for many models: openrouter.ai/keys",
    },
    ProviderDef {
        name: "OpenAI",
        vendor: "openai",
        key_account: Some("OPENAI_API_KEY"),
        default_model: "gpt-6-luna",
        key_hint: "platform.openai.com/api-keys",
    },
    ProviderDef {
        name: "Anthropic",
        vendor: "anthropic",
        key_account: Some("ANTHROPIC_API_KEY"),
        default_model: "claude-haiku-5-5",
        key_hint: "console.anthropic.com/settings/keys",
    },
    ProviderDef {
        name: "Gemini",
        vendor: "gemini",
        key_account: Some("GEMINI_API_KEY"),
        default_model: "gemini-3.1-flash-lite",
        key_hint: "aistudio.google.com/apikey",
    },
    ProviderDef {
        name: "DeepSeek",
        vendor: "deepseek",
        key_account: Some("DEEPSEEK_API_KEY"),
        default_model: "deepseek-flash",
        key_hint: "platform.deepseek.com/api_keys",
    },
    ProviderDef {
        name: "OpenCode",
        vendor: "openai-compatible",
        key_account: Some("OPENAI_COMPATIBLE_API_KEY"),
        default_model: "claude-haiku-5-5",
        key_hint: "OpenCode Zen / Go (opencode.ai/zen/go/v1) — uses OPENAI_COMPATIBLE_API_KEY",
    },
    ProviderDef {
        name: "OpenAI-compatible",
        vendor: "openai-compatible",
        key_account: Some("OPENAI_COMPATIBLE_API_KEY"),
        default_model: "deepseek-v4.1-flash",
        key_hint: "Any OpenAI-compatible endpoint (configured via base URL or .env)",
    },
    ProviderDef {
        name: "Local",
        vendor: "ollama",
        key_account: None,
        default_model: "qwen3-vl:4b-instruct",
        key_hint: "Runs locally with Ollama, no key needed",
    },
    ProviderDef {
        name: "ChatGPT plan",
        vendor: "chatgpt",
        key_account: None,
        default_model: "default",
        key_hint: "Uses your own Codex CLI (codex login), no API key",
    },
    ProviderDef {
        name: "Demo",
        vendor: "fake",
        key_account: None,
        default_model: "demo",
        key_hint: "A scripted model for a first look: no key, no network",
    },
];

pub const VOICE_LANGUAGES: &[(&str, &str)] = &[
    ("", "Detect automatically"),
    ("en", "English"),
    ("es", "Spanish"),
    ("fr", "French"),
    ("de", "German"),
    ("pt", "Portuguese (Brazil)"),
    ("ar", "Arabic"),
    ("hi", "Hindi"),
    ("zh", "Chinese"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("ru", "Russian"),
];

pub const CLOUD_VOICES: &[&str] = &["alloy", "ash", "coral", "echo", "fable", "nova", "onyx", "sage", "shimmer"];

#[derive(Clone, Debug)]
pub struct LocalSpeechModelDef {
    pub id: &'static str,
    pub name: &'static str,
    pub size: &'static str,
    pub note: &'static str,
    pub is_default: bool,
}

pub const LOCAL_SPEECH_MODELS: &[LocalSpeechModelDef] = &[
    LocalSpeechModelDef {
        id: "parakeet:v3",
        name: "Parakeet v3",
        size: "670 MB",
        note: "Recommended. Accurate and quick, 25 European languages.",
        is_default: true,
    },
    LocalSpeechModelDef {
        id: "canary:180m-flash",
        name: "Canary 180M Flash",
        size: "580 MB",
        note: "Fastest, but misses more words. English, French, German or Spanish.",
        is_default: false,
    },
    LocalSpeechModelDef {
        id: "whisper:small",
        name: "Whisper Small",
        size: "250 MB",
        note: "Smallest, 99 languages. Good balance of speed and accuracy.",
        is_default: false,
    },
    LocalSpeechModelDef {
        id: "whisper:turbo",
        name: "Whisper Turbo",
        size: "1.1 GB",
        note: "Accurate, 99 languages. Uses up to 4 GB of memory.",
        is_default: false,
    },
];

#[derive(Clone, Debug, PartialEq)]
pub enum SpeechModelState {
    Checking,
    Unavailable,
    Missing,
    Ready,
    Downloading(f32),
    Failed(String),
}

pub fn provider_by_name(name: &str) -> &'static ProviderDef {
    PROVIDERS
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case(name))
        .unwrap_or(&PROVIDERS[0])
}

pub fn provider_spec(provider: &str, model: &str) -> String {
    let p = provider_by_name(provider);
    let m = model.trim();
    format!("{}:{}", p.vendor, if m.is_empty() { p.default_model } else { m })
}

pub fn effective_mode(requested: InputMode, provider: &str, drive_consent: bool) -> InputMode {
    if provider_by_name(provider).scripted() {
        return if requested == InputMode::Guide {
            InputMode::Guide
        } else {
            InputMode::DryRun
        };
    }
    if requested == InputMode::Drive && !drive_consent {
        return InputMode::Background;
    }
    requested
}

pub fn key_accounts() -> Vec<&'static str> {
    PROVIDERS.iter().filter_map(|p| p.key_account).collect()
}

// =============================================================================
// Disclosure (`Disclosure.swift`)
// =============================================================================

pub fn company_for_vendor(vendor: &str) -> Option<&'static str> {
    match vendor.to_ascii_lowercase().as_str() {
        "openrouter" => Some("OpenRouter"),
        "openai" | "openai-responses" | "openai-realtime" | "realtime" | "openai-decisions"
        | "decisions" | "chatgpt" | "codex" => Some("OpenAI"),
        "anthropic" | "claude" => Some("Anthropic"),
        "gemini" | "google" | "gemini-live" | "gemini-duplex" | "gemini-computer-use" => {
            Some("Google")
        }
        "deepseek" => Some("DeepSeek"),
        "dashscope" | "qwen" | "qwen-omni" => Some("Alibaba Cloud"),
        "vercel" => Some("Vercel"),
        "groq" => Some("Groq"),
        "jev" | "typesafe" => Some("TypeSafe"),
        _ => None,
    }
}

pub fn model_company(model: &str) -> Option<&'static str> {
    let (prefix, _) = model.split_once('/')?;
    match prefix.to_ascii_lowercase().as_str() {
        "google" => Some("Google"),
        "openai" => Some("OpenAI"),
        "anthropic" => Some("Anthropic"),
        "meta-llama" | "meta" => Some("Meta"),
        "mistralai" | "mistral" => Some("Mistral"),
        "qwen" => Some("Alibaba Cloud"),
        "x-ai" | "xai" => Some("xAI"),
        "deepseek" => Some("DeepSeek"),
        "moonshotai" => Some("Moonshot AI"),
        "z-ai" => Some("Zhipu AI"),
        "amazon" => Some("Amazon"),
        "microsoft" => Some("Microsoft"),
        "cohere" => Some("Cohere"),
        _ => None,
    }
}

pub fn is_loopback_host(host: &str) -> bool {
    let h = host.trim().trim_matches(|c| c == '[' || c == ']').to_ascii_lowercase();
    if h == "localhost" || h == "::1" || h == "0:0:0:0:0:0:0:1" {
        return true;
    }
    let parts: Vec<&str> = h.split('.').collect();
    parts.len() == 4 && parts[0] == "127" && parts.iter().all(|p| p.parse::<u8>().is_ok())
}

pub fn extract_host(raw_url: &str) -> Option<String> {
    let after_scheme = raw_url.split_once("://").map(|(_, r)| r).unwrap_or(raw_url);
    let authority = after_scheme.split('/').next()?;
    let host_port = authority.rsplit('@').next()?;
    let host = if let Some(rest) = host_port.strip_prefix('[') {
        rest.split(']').next()?
    } else {
        host_port.split(':').next()?
    };
    (!host.is_empty()).then(|| host.to_string())
}

pub fn remote_server_label(base_url: Option<&str>, label: &str) -> Option<String> {
    let raw = base_url?.trim();
    if raw.is_empty() {
        return None;
    }
    let Some(host) = extract_host(raw) else {
        return Some(format!("the {label} server at {raw}"));
    };
    if is_loopback_host(&host) {
        None
    } else {
        Some(format!("the {label} server at {host}"))
    }
}

pub fn format_list(names: &[String]) -> String {
    match names.len() {
        0 => String::new(),
        1 => names[0].clone(),
        n => format!("{} and {}", names[..n - 1].join(", "), names[n - 1]),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Consent {
    pub accepted: Option<Vec<String>>,
}

impl Consent {
    pub fn unaccepted(&self, recipients: &[String]) -> Vec<String> {
        let Some(acc) = &self.accepted else {
            return recipients.to_vec();
        };
        let set: HashSet<&str> = acc.iter().map(String::as_str).collect();
        recipients
            .iter()
            .filter(|r| !set.contains(r.as_str()))
            .cloned()
            .collect()
    }

    pub fn covers(&self, recipients: &[String]) -> bool {
        self.accepted.is_some() && self.unaccepted(recipients).is_empty()
    }

    pub fn accept(&mut self, recipients: &[String]) {
        let mut set: HashSet<String> = self
            .accepted
            .clone()
            .unwrap_or_default()
            .into_iter()
            .collect();
        for r in recipients {
            set.insert(r.clone());
        }
        let mut sorted: Vec<String> = set.into_iter().collect();
        sorted.sort();
        self.accepted = Some(sorted);
    }
}

// =============================================================================
// Tasks, Steps & History (`AppState.swift`)
// =============================================================================

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StepStatus {
    Done,
    Active,
    Waiting,
    Todo,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub id: String,
    pub line: String,
    pub text: String,
    pub status: StepStatus,
    #[serde(default = "default_true")]
    pub ok: bool,
    #[serde(default)]
    pub via: String,
    pub see: Option<f64>,
    pub send: Option<f64>,
    pub think: Option<f64>,
    pub act: Option<f64>,
    pub app: Option<f64>,
    pub check: Option<f64>,
    pub waited_ms: Option<f64>,
}

fn default_true() -> bool {
    true
}

impl Step {
    pub fn total_ms(&self) -> f64 {
        [self.see, self.send, self.think, self.act, self.app, self.check]
            .into_iter()
            .flatten()
            .sum()
    }

    pub fn words_for_line(line: &str) -> String {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("type ") {
            let clean = rest.trim().trim_matches('"');
            return format!("Typed \"{clean}\"");
        }
        if t.starts_with("double ") {
            return "Double-clicked".to_string();
        }
        if t.starts_with("click ") {
            return "Clicked".to_string();
        }
        if let Some(rest) = t.strip_prefix("press ") {
            return format!("Pressed {}", rest.trim());
        }
        if t.starts_with("scroll") {
            return "Scrolled".to_string();
        }
        if t.starts_with("drag ") {
            return "Dragged".to_string();
        }
        if t.starts_with("move ") {
            return "Moved".to_string();
        }
        if let Some(rest) = t.strip_prefix("wait ") {
            return format!("Waited {} ms", rest.trim());
        }
        if let Some(rest) = t.strip_prefix("say ") {
            let clean = rest.trim().trim_matches('"');
            return format!("Said \"{clean}\"");
        }
        if let Some(rest) = t.strip_prefix("done") {
            let clean = rest.trim().trim_matches('"');
            return if clean.is_empty() {
                "Done".to_string()
            } else {
                clean.to_string()
            };
        }
        if t.starts_with("box ") || t.starts_with("highlight ") {
            return "Highlighted".to_string();
        }
        if t.starts_with("circle ") || t.starts_with("ellipse ") {
            return "Circled".to_string();
        }
        if t.starts_with("arrow ") {
            return "Drew an arrow".to_string();
        }
        if t.starts_with("line ") {
            return "Drew a line".to_string();
        }
        if t.starts_with("step ") {
            return "Showed step".to_string();
        }
        if t.starts_with("label ") || t.starts_with("text ") {
            return "Labelled".to_string();
        }
        if t.starts_with("card ") {
            return "Showed a note".to_string();
        }
        if t.starts_with("answer ") {
            return "Answered".to_string();
        }
        if t == "clear" {
            return "Cleared the drawings".to_string();
        }
        if t.starts_with("erase ") {
            return "Erased a drawing".to_string();
        }
        if let Some(rest) = t.strip_prefix("open ") {
            return format!("Opened {}", rest.trim().trim_matches('"'));
        }
        if t.starts_with("point ") {
            return "Pointed".to_string();
        }
        t.to_string()
    }

    pub fn redacted_for_disk(&self) -> Self {
        let mut s = self.clone();
        let trimmed = s.line.trim();
        if let Some(rest) = trimmed.strip_prefix("type ") {
            let val = rest.trim().trim_matches('"');
            let n = val.chars().count();
            let unit = if n == 1 { "char" } else { "chars" };
            s.line = format!("type [typed {n} {unit}]");
            s.text = format!("Typed {n} {unit}");
        }
        s
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TaskRecord {
    pub id: String,
    pub run: Option<String>,
    pub title: String,
    pub state: String, // active | queued | done | stopped
    pub started: f64,
    pub ended: Option<f64>,
    pub mode: String,
    #[serde(default)]
    pub notes: Vec<String>,
    #[serde(default)]
    pub steps: Vec<Step>,
}

impl TaskRecord {
    pub fn duration(&self, now: f64) -> f64 {
        (self.ended.unwrap_or(now) - self.started).max(0.0)
    }

    pub fn landed(&self) -> bool {
        self.state == "done"
    }

    pub fn title_is_redacted(&self) -> bool {
        self.title.contains("[typed ")
    }

    pub fn redacted_for_disk(&self) -> Self {
        let mut r = self.clone();
        r.steps = self.steps.iter().map(Step::redacted_for_disk).collect();
        r
    }
}

// =============================================================================
// Onboarding State Machine (`Onboarding.swift`)
// =============================================================================

#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum OnboardingTab {
    Agent = 0,
    Permissions = 1,
    Voice = 2,
}

impl OnboardingTab {
    pub const ALL: [Self; 3] = [Self::Agent, Self::Permissions, Self::Voice];

    pub fn name(self) -> &'static str {
        match self {
            Self::Agent => "Agent",
            Self::Permissions => "Permissions",
            Self::Voice => "Voice",
        }
    }

    pub fn number(self) -> usize {
        self as usize + 1
    }
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum OnboardingStep {
    Agent = 0,
    Share = 1,
    Permissions = 2,
    Voice = 3,
    Practice = 4,
}

impl OnboardingStep {
    pub const ALL: [Self; 5] = [
        Self::Agent,
        Self::Share,
        Self::Permissions,
        Self::Voice,
        Self::Practice,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Agent => "agent",
            Self::Share => "share",
            Self::Permissions => "permissions",
            Self::Voice => "voice",
            Self::Practice => "practice",
        }
    }

    pub fn from_key(k: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == k)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Agent => "Agent",
            Self::Share => "What is sent",
            Self::Permissions => "Permissions",
            Self::Voice => "Voice",
            Self::Practice => "Practice",
        }
    }

    pub fn tab(self) -> Option<OnboardingTab> {
        match self {
            Self::Agent | Self::Share => Some(OnboardingTab::Agent),
            Self::Permissions => Some(OnboardingTab::Permissions),
            Self::Voice => Some(OnboardingTab::Voice),
            Self::Practice => None,
        }
    }

    pub fn is_gate(self) -> bool {
        matches!(self, Self::Share | Self::Permissions)
    }

    pub fn next_step(self) -> Option<Self> {
        match self {
            Self::Agent => Some(Self::Share),
            Self::Share => Some(Self::Permissions),
            Self::Permissions => Some(Self::Voice),
            Self::Voice => Some(Self::Practice),
            Self::Practice => None,
        }
    }

    pub fn prev_step(self) -> Option<Self> {
        match self {
            Self::Agent => None,
            Self::Share => Some(Self::Agent),
            Self::Permissions => Some(Self::Share),
            Self::Voice => Some(Self::Permissions),
            Self::Practice => Some(Self::Voice),
        }
    }
}

#[derive(Clone, Debug)]
pub struct OnboardingFlow {
    pub step: OnboardingStep,
    pub seen: HashSet<OnboardingStep>,
    pub finished: bool,
}

impl Default for OnboardingFlow {
    fn default() -> Self {
        Self::new(OnboardingStep::Agent)
    }
}

impl OnboardingFlow {
    pub fn new(step: OnboardingStep) -> Self {
        let mut seen = HashSet::new();
        seen.insert(step);
        Self {
            step,
            seen,
            finished: false,
        }
    }

    pub fn walked_to(target: OnboardingStep) -> Self {
        let mut f = Self::new(OnboardingStep::Agent);
        while f.step < target {
            if !f.next(true, false) {
                break;
            }
        }
        f
    }

    pub fn resume(saved: Option<&str>, consent_covered: bool, permissions_granted: bool) -> Self {
        let mut f = Self::new(OnboardingStep::Agent);
        let Some(target) = saved.and_then(OnboardingStep::from_key) else {
            return f;
        };
        while f.step < target {
            if !f.next(consent_covered, permissions_granted) {
                break;
            }
        }
        f
    }

    pub fn can_go_back(&self) -> bool {
        self.step != OnboardingStep::Agent && !self.finished
    }

    pub fn can_skip(&self) -> bool {
        matches!(self.step, OnboardingStep::Agent | OnboardingStep::Voice) && !self.finished
    }

    pub fn can_continue(&self, consent_covered: bool) -> bool {
        if self.finished {
            return false;
        }
        match self.step {
            OnboardingStep::Share => consent_covered,
            OnboardingStep::Practice => self.can_finish(consent_covered),
            _ => true,
        }
    }

    pub fn can_finish(&self, consent_covered: bool) -> bool {
        consent_covered
            && self.seen.contains(&OnboardingStep::Share)
            && self.seen.contains(&OnboardingStep::Permissions)
    }

    pub fn can_enter(&self, s: OnboardingStep, consent_covered: bool) -> bool {
        s <= OnboardingStep::Share
            || (consent_covered && self.seen.contains(&OnboardingStep::Share))
    }

    pub fn next(&mut self, consent_covered: bool, permissions_granted: bool) -> bool {
        if !self.can_continue(consent_covered) {
            return false;
        }
        let Some(mut n) = self.step.next_step() else {
            self.finished = true;
            return true;
        };
        if !self.can_enter(n, consent_covered) {
            return false;
        }
        if n == OnboardingStep::Permissions && permissions_granted {
            self.seen.insert(OnboardingStep::Permissions);
            n = OnboardingStep::Voice;
        }
        self.step = n;
        self.seen.insert(n);
        true
    }

    pub fn back(&mut self) -> bool {
        if !self.can_go_back() {
            return false;
        }
        if let Some(p) = self.step.prev_step() {
            self.step = p;
            self.seen.insert(p);
            return true;
        }
        false
    }

    pub fn skip_target(&self) -> Option<OnboardingStep> {
        if !self.can_skip() {
            return None;
        }
        OnboardingStep::ALL
            .into_iter()
            .find(|s| *s > self.step && s.is_gate())
            .or(Some(OnboardingStep::Practice))
    }

    pub fn skip(&mut self, consent_covered: bool) -> bool {
        let Some(target) = self.skip_target() else {
            return false;
        };
        if !self.can_enter(target, consent_covered) {
            return false;
        }
        self.step = target;
        self.seen.insert(target);
        true
    }
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum GuidePhase {
    Idle = 0,
    Asked = 1,
    ClickField = 2,
    Typing = 3,
    PressSearch = 4,
    Done = 5,
}

impl GuidePhase {
    pub const SCRIPT: [Self; 5] = [
        Self::Asked,
        Self::ClickField,
        Self::Typing,
        Self::PressSearch,
        Self::Done,
    ];

    pub fn running(self) -> bool {
        !matches!(self, Self::Idle | Self::Done)
    }

    pub fn caption(self) -> &'static str {
        match self {
            Self::Idle => "Watch it search a practice app.",
            Self::Asked => "You said: search the directory for Jev.",
            Self::ClickField => "Clicking the search field",
            Self::Typing => "Typing Jev",
            Self::PressSearch => "Pressing Search",
            Self::Done => "Done. Your pointer never moved.",
        }
    }
}

// =============================================================================
// Connection, Memory, Permissions & Persisted Settings
// =============================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectionStatus {
    Off,
    Connecting,
    Connected,
    Unreachable(String),
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub text: String,
    #[serde(default)]
    pub ts: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MemoryContents {
    #[serde(default)]
    pub preferences: Vec<MemoryEntry>,
    #[serde(default)]
    pub tasks: Vec<MemoryEntry>,
}

impl MemoryContents {
    pub fn is_empty(&self) -> bool {
        self.preferences.is_empty() && self.tasks.is_empty()
    }

    pub fn context_summary(&self) -> String {
        let mut lines = Vec::new();
        for p in self.preferences.iter().take(8) {
            lines.push(format!("Preference: {}", p.text));
        }
        for t in self.tasks.iter().take(8) {
            lines.push(format!("Recent task: {}", t.text));
        }
        let s = lines.join("\n");
        s.chars().take(2000).collect()
    }
}

#[derive(Clone, Debug, Default)]
pub struct LinuxPermissions {
    pub input_control: bool,
    pub screen_capture: bool,
    pub microphone: bool,
}

impl LinuxPermissions {
    pub fn detect() -> Self {
        let input_control = std::fs::OpenOptions::new()
            .write(true)
            .open("/dev/uinput")
            .is_ok()
            || which_exists("wtype");
        let screen_capture = which_exists("grim")
            || std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var_os("DISPLAY").is_some();
        let microphone = which_exists("pw-record") || which_exists("parec");
        Self {
            input_control,
            screen_capture,
            microphone,
        }
    }

    pub fn grants(&self) -> [bool; 3] {
        [self.input_control, self.screen_capture, self.microphone]
    }

    pub fn granted_count(&self) -> usize {
        self.grants().into_iter().filter(|&b| b).count()
    }
}

fn which_exists(bin: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|dir| dir.join(bin).is_file())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PersistedSettings {
    pub mode: InputMode,
    pub brain_url: String,
    pub provider: String,
    pub model: String,
    pub custom_base_url: String,
    pub drive_consent: bool,
    pub confirm_risky: bool,
    pub countdown: u32,
    pub show_buddy: bool,
    pub follow_cursor: bool,
    pub speed: f32,
    pub let_model_see_freefall: bool,
    pub hide_password_managers: bool,
    pub drawing_on: bool,
    pub drawings_visible: bool,
    pub cursor_speed: CursorSpeed,
    pub onboarded: bool,
    pub onboarding_resume_step: Option<String>,
    pub capture_mode: CaptureMode,
    pub private_app: String,
    pub consent: Consent,
    pub auto_start_brain: bool,
    pub update_daily: bool,
    pub voice_local: bool,
    pub voice_language: String,
    pub speech_model: String,
    pub live_provider: String,
    pub voice_on: bool,
    pub voice_engine: SpeechEngineKind,
    pub voice_name: String,
    pub voice_rate: f32,
    pub pointer_tolerance: PointerTolerance,
    pub talk_shortcut: String,
    pub open_shortcut: Option<String>,
    pub stop_shortcut: Option<String>,
    pub microphone_uid: Option<String>,
    pub memory_enabled: bool,
    pub appearance: AppearancePreference,
    pub launch_at_login: bool,
}

impl Default for PersistedSettings {
    fn default() -> Self {
        Self {
            mode: InputMode::Background,
            brain_url: DEFAULT_BRAIN_URL.to_string(),
            provider: "OpenAI".to_string(),
            model: "gpt-6-luna".to_string(),
            custom_base_url: String::new(),
            drive_consent: true,
            confirm_risky: true,
            countdown: 8,
            show_buddy: true,
            follow_cursor: true,
            speed: 0.5,
            let_model_see_freefall: false,
            hide_password_managers: true,
            drawing_on: true,
            drawings_visible: true,
            cursor_speed: CursorSpeed::Normal,
            onboarded: false,
            onboarding_resume_step: None,
            capture_mode: CaptureMode::Screen,
            private_app: String::new(),
            consent: Consent::default(),
            auto_start_brain: true,
            update_daily: false,
            voice_local: false,
            voice_language: String::new(),
            speech_model: String::new(),
            live_provider: DEFAULT_LIVE_PROVIDER.to_string(),
            voice_on: false,
            voice_engine: SpeechEngineKind::System,
            voice_name: String::new(),
            voice_rate: 0.5,
            pointer_tolerance: PointerTolerance::Standard,
            talk_shortcut: "Ctrl+Space".to_string(),
            open_shortcut: Some("Shift+Super+Space".to_string()),
            stop_shortcut: None,
            microphone_uid: None,
            memory_enabled: true,
            appearance: AppearancePreference::System,
            launch_at_login: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ModelOffer {
    pub note: String,
    pub title: String,
    pub provider: Option<String>,
}

/// Complete app state matching `AppState.swift`.
pub struct AppState {
    pub settings: PersistedSettings,
    pub keys: HashMap<String, String>,
    pub env_defaults: HashMap<String, String>,
    pub status: ConnectionStatus,
    pub label: BuddyState,
    pub tasks: Vec<TaskRecord>,
    pub draft: String,
    pub listening: bool,
    pub live: bool,
    pub live_detail: Option<String>,
    pub brain_note: Option<String>,
    pub answer: Option<String>,
    pub answer_note: Option<String>,
    pub answer_is_problem: bool,
    pub shortcut_note: Option<String>,
    pub open_shortcut_note: Option<String>,
    pub talk_moved_note: Option<String>,
    pub update_note: Option<String>,
    pub brain_session: Option<String>,
    pub brain_reports_voice_local: Option<bool>,
    pub brain_reports_specs: Vec<String>,
    pub brain_reports_speech: Option<String>,
    pub brain_reports_screen_local: Option<bool>,
    pub brain_reports_decider: Option<String>,
    pub needs_disclosure: bool,
    pub wants_live: bool,
    pub memory: MemoryContents,
    pub app_notes: HashMap<String, Vec<String>>,
    pub app_notes_enabled: bool,
    pub permissions: LinuxPermissions,
    pub speech_states: HashMap<String, SpeechModelState>,
    pub speech_working: Option<String>,
    pub microphones: Vec<(String, String)>, // (uid, display_name)
    pub shareable_apps: Vec<String>,
    pub agent_accounts: HashMap<String, String>, // cli -> "signed_in" | "signed_out" | "missing"
    pub persist_enabled: bool,
}

impl AppState {
    pub fn load() -> Self {
        let env_defaults = load_dotenv();
        let keys = load_keys(&env_defaults);
        let settings_path = config_dir().join("linux-app.json");
        let existed = settings_path.exists();
        let mut settings = fs::read_to_string(&settings_path)
            .ok()
            .and_then(|s| serde_json::from_str::<PersistedSettings>(&s).ok())
            .unwrap_or_default();

        // If fresh install and .env already configures a provider, adopt it automatically.
        let is_opencode_env = env_defaults
            .get("FREEFALL_OPENAI_COMPATIBLE_BASE_URL")
            .is_some_and(|u| u.to_ascii_lowercase().contains("opencode.ai"));
        if !existed {
            if is_opencode_env && keys.contains_key("OPENAI_COMPATIBLE_API_KEY") {
                settings.provider = "OpenCode".to_string();
                settings.model = env_defaults
                    .get("FREEFALL_PROVIDER")
                    .and_then(|s| s.split_once(':').map(|(_, m)| m.to_string()))
                    .filter(|m| !m.trim().is_empty())
                    .unwrap_or_else(|| "claude-haiku-5-5".to_string());
                settings.custom_base_url = env_defaults
                    .get("FREEFALL_OPENAI_COMPATIBLE_BASE_URL")
                    .cloned()
                    .unwrap_or_else(|| OPENCODE_BASE_URL.to_string());
            } else if let Some(prov_spec) = env_defaults.get("FREEFALL_PROVIDER") {
                if let Some((vendor, model)) = prov_spec.split_once(':') {
                    if let Some(def) = PROVIDERS.iter().find(|p| p.vendor.eq_ignore_ascii_case(vendor))
                    {
                        settings.provider = def.name.to_string();
                        settings.model = model.to_string();
                    }
                }
            } else if keys.contains_key("OPENAI_COMPATIBLE_API_KEY") {
                settings.provider = "OpenAI-compatible".to_string();
                settings.model = "deepseek-v4.1-flash".to_string();
            } else if keys.contains_key("OPENROUTER_API_KEY") {
                settings.provider = "OpenRouter".to_string();
                settings.model = provider_by_name("OpenRouter").default_model.to_string();
            } else if keys.contains_key("OPENAI_API_KEY") {
                settings.provider = "OpenAI".to_string();
                settings.model = provider_by_name("OpenAI").default_model.to_string();
            } else if keys.contains_key("ANTHROPIC_API_KEY") {
                settings.provider = "Anthropic".to_string();
                settings.model = provider_by_name("Anthropic").default_model.to_string();
            } else if keys.contains_key("GEMINI_API_KEY") {
                settings.provider = "Gemini".to_string();
                settings.model = provider_by_name("Gemini").default_model.to_string();
            } else {
                settings.provider = "Demo".to_string();
                settings.model = "demo".to_string();
            }
            if settings.custom_base_url.is_empty()
                && let Some(base) = env_defaults.get("FREEFALL_OPENAI_COMPATIBLE_BASE_URL")
            {
                settings.custom_base_url = base.clone();
            }
        } else if settings.custom_base_url.is_empty()
            && let Some(base) = env_defaults.get("FREEFALL_OPENAI_COMPATIBLE_BASE_URL")
        {
            settings.custom_base_url = base.clone();
        }

        // Auto-select an already-downloaded local speech model when none is picked and no OpenAI key is set.
        if settings.speech_model.is_empty() && !keys.contains_key("OPENAI_API_KEY") {
            if let Some(best) = detect_installed_local_speech_model() {
                settings.speech_model = best.to_string();
                settings.voice_local = true;
            }
        }

        let tasks = load_history();
        let memory = load_memory();
        let permissions = LinuxPermissions::detect();
        let mut speech_states = HashMap::new();
        for m in LOCAL_SPEECH_MODELS {
            speech_states.insert(m.id.to_string(), SpeechModelState::Checking);
        }

        Self {
            settings,
            keys,
            env_defaults,
            status: ConnectionStatus::Off,
            label: BuddyState::Idle,
            tasks,
            draft: String::new(),
            listening: false,
            live: false,
            live_detail: None,
            brain_note: None,
            answer: None,
            answer_note: None,
            answer_is_problem: false,
            shortcut_note: None,
            open_shortcut_note: None,
            talk_moved_note: None,
            update_note: None,
            brain_session: None,
            brain_reports_voice_local: None,
            brain_reports_specs: Vec::new(),
            brain_reports_speech: None,
            brain_reports_screen_local: None,
            brain_reports_decider: None,
            needs_disclosure: false,
            wants_live: false,
            memory,
            app_notes: HashMap::new(),
            app_notes_enabled: true,
            permissions,
            speech_states,
            speech_working: None,
            microphones: detect_microphones(),
            shareable_apps: detect_running_apps(),
            agent_accounts: HashMap::new(),
            persist_enabled: true,
        }
    }

    /// Sample state matching `Shots.sample()` in `Shots.swift` for `--shot` verification.
    pub fn sample_for_shot() -> Self {
        let mut s = Self::load();
        s.persist_enabled = false;
        s.settings.provider = "OpenAI".to_string();
        s.settings.model = "gpt-6-luna".to_string();
        s.settings.mode = InputMode::Background;
        s.settings.countdown = 3;
        s.settings.onboarded = true;
        s.settings.consent.accept(&["OpenAI".to_string()]);
        s.keys.insert("OPENAI_API_KEY".to_string(), "sk-shot-sample".to_string());
        s.status = ConnectionStatus::Connected;
        s.label = BuddyState::Waiting;
        let now = now_epoch_secs();
        let mk_step = |id: &str, line: &str, text: &str, st: StepStatus, c: &[f64], waited: Option<f64>| Step {
            id: id.to_string(),
            line: line.to_string(),
            text: text.to_string(),
            status: st,
            ok: st != StepStatus::Failed,
            via: "ax".to_string(),
            see: c.first().copied(),
            send: c.get(1).copied(),
            think: c.get(2).copied(),
            act: c.get(3).copied(),
            app: c.get(4).copied(),
            check: c.get(5).copied(),
            waited_ms: waited,
        };
        let current = TaskRecord {
            id: "9".to_string(),
            run: Some("shot/9".to_string()),
            title: "Search for Jev".to_string(),
            state: "active".to_string(),
            started: now - 8.0,
            ended: None,
            mode: "background".to_string(),
            notes: vec![],
            steps: vec![
                mk_step("c1", "say \"search for Jev\"", "Heard \"search for Jev\"", StepStatus::Done, &[120.0, 60.0, 520.0, 40.0, 80.0, 80.0], None),
                mk_step("c2", "click 712 116", "Clicked the search field", StepStatus::Done, &[90.0, 40.0, 610.0, 60.0, 210.0, 130.0], None),
                mk_step("c3", "type \"Jev\"", "Typed \"Jev\"", StepStatus::Done, &[80.0, 40.0, 430.0, 90.0, 120.0, 80.0], None),
                mk_step("c4", "click 852 116", "Press Search", StepStatus::Waiting, &[], None),
                mk_step("c5", "done \"Check the results\"", "Check the results", StepStatus::Todo, &[], None),
            ],
        };
        let t1 = TaskRecord {
            id: "8".to_string(),
            run: Some("shot/8".to_string()),
            title: "Search for Jev".to_string(),
            state: "done".to_string(),
            started: now - 600.0,
            ended: Some(now - 591.6),
            mode: "background".to_string(),
            notes: vec!["Typed Jev in Directory and pressed Search after the 3 s confirm. One result, Jev Lindqvist.".to_string()],
            steps: vec![
                mk_step("a1", "click 712 116", "Clicked the search field", StepStatus::Done, &[90.0, 40.0, 610.0, 120.0, 180.0, 100.0], None),
                mk_step("a2", "type \"Jev\"", "Typed into the field", StepStatus::Done, &[80.0, 40.0, 430.0, 90.0, 120.0, 80.0], None),
                mk_step("a3", "click 852 116", "Pressed Search", StepStatus::Done, &[90.0, 40.0, 410.0, 3260.0, 120.0, 100.0], Some(3000.0)),
                mk_step("a4", "check \"Results for Jev\"", "Confirmed one result", StepStatus::Done, &[60.0, 30.0, 300.0, 0.0, 0.0, 70.0], None),
            ],
        };
        let t2 = TaskRecord {
            id: "7".to_string(),
            run: Some("shot/7".to_string()),
            title: "Rename the Q4 deck in Files".to_string(),
            state: "done".to_string(),
            started: now - 7200.0,
            ended: Some(now - 7186.0),
            mode: "background".to_string(),
            notes: vec![],
            steps: vec![],
        };
        let t3 = TaskRecord {
            id: "6".to_string(),
            run: Some("shot/6".to_string()),
            title: "Find the Kitehouse invoice in Mail".to_string(),
            state: "done".to_string(),
            started: now - 14400.0,
            ended: Some(now - 14378.0),
            mode: "dry-run".to_string(),
            notes: vec![],
            steps: vec![],
        };
        let t4 = TaskRecord {
            id: "5".to_string(),
            run: Some("shot/5".to_string()),
            title: "Book Thursday 3 pm with Sam".to_string(),
            state: "stopped".to_string(),
            started: now - 90000.0,
            ended: Some(now - 89991.0),
            mode: "background".to_string(),
            notes: vec![],
            steps: vec![],
        };
        s.tasks = vec![current, t1, t2, t3, t4];
        s
    }

    pub fn save_settings(&self) {
        if !self.persist_enabled {
            return;
        }
        let dir = config_dir();
        let _ = fs::create_dir_all(&dir);
        if let Ok(json) = serde_json::to_string_pretty(&self.settings) {
            let _ = fs::write(dir.join("linux-app.json"), json);
        }
    }

    pub fn save_key(&mut self, account: &str, value: &str) -> bool {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return false;
        }
        self.keys.insert(account.to_string(), trimmed.to_string());
        if self.persist_enabled {
            let dir = config_dir();
            let _ = fs::create_dir_all(&dir);
            let path = dir.join("keys.json");
            if let Ok(json) = serde_json::to_string_pretty(&self.keys) {
                if fs::write(&path, json).is_ok() {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
                    }
                } else {
                    return false;
                }
            }
        }
        // On Demo model, switch automatically to this key's provider (matching AppState.keySaved).
        if self.settings.provider.eq_ignore_ascii_case("Demo") {
            if let Some(def) = PROVIDERS.iter().find(|p| p.key_account == Some(account)) {
                self.settings.provider = def.name.to_string();
                self.settings.model = def.default_model.to_string();
                self.save_settings();
            }
        }
        true
    }

    pub fn has_key(&self, account: &str) -> bool {
        self.keys
            .get(account)
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false)
    }

    pub fn save_history(&self) {
        if !self.persist_enabled {
            return;
        }
        let dir = data_dir();
        let _ = fs::create_dir_all(&dir);
        let retained = self.retained_history();
        let persisted: Vec<TaskRecord> = retained.iter().map(TaskRecord::redacted_for_disk).collect();
        if let Ok(json) = serde_json::to_string_pretty(&persisted) {
            let _ = fs::write(dir.join("history.json"), json);
        }
    }

    fn retained_history(&self) -> Vec<TaskRecord> {
        let prefix = format!("{}/", self.brain_session.as_deref().unwrap_or(""));
        let mut kept = 0usize;
        self.tasks
            .iter()
            .filter(|t| {
                if (t.state == "active" || t.state == "queued")
                    && t.run.as_deref().is_some_and(|r| r.starts_with(&prefix))
                {
                    return true;
                }
                kept += 1;
                kept <= 200
            })
            .cloned()
            .collect()
    }

    pub fn save_memory(&self) {
        if !self.persist_enabled {
            return;
        }
        let dir = freefall_dot_dir();
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("memory.json");
        if let Ok(json) = serde_json::to_string_pretty(&self.memory) {
            let _ = fs::write(&path, json);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
            }
        }
    }

    pub fn clear_memory(&mut self) {
        self.memory = MemoryContents::default();
        self.save_memory();
    }

    pub fn record_task_memory(&mut self, title: &str) {
        if !self.settings.memory_enabled || title.trim().is_empty() {
            return;
        }
        self.memory
            .tasks
            .retain(|e| !e.text.eq_ignore_ascii_case(title));
        self.memory.tasks.insert(
            0,
            MemoryEntry {
                text: title.to_string(),
                ts: now_epoch_secs(),
            },
        );
        self.memory.tasks.truncate(20);
        self.save_memory();
    }

    pub fn effective_mode(&self) -> InputMode {
        effective_mode(
            self.settings.mode,
            &self.settings.provider,
            self.settings.drive_consent,
        )
    }

    /// Select an input mode from user interaction. Explicitly choosing `Drive`
    /// grants `drive_consent` so the Drive segment is never dead-locked, while
    /// Settings > Safety can still revoke `drive_consent` back to `Background`.
    pub fn select_mode(&mut self, mode: InputMode) -> bool {
        let mut changed = false;
        if mode == InputMode::Drive && !self.settings.drive_consent {
            self.settings.drive_consent = true;
            changed = true;
        }
        if self.settings.mode != mode {
            self.settings.mode = mode;
            changed = true;
        }
        if changed {
            self.save_settings();
        }
        changed
    }

    /// Toggle `drive_consent` from Settings > Safety; revoking falls back to Background.
    pub fn set_drive_consent(&mut self, allowed: bool) {
        self.settings.drive_consent = allowed;
        if !allowed && self.settings.mode == InputMode::Drive {
            self.settings.mode = InputMode::Background;
        }
        self.save_settings();
    }

    pub fn provider_spec(&self) -> String {
        provider_spec(&self.settings.provider, &self.settings.model)
    }

    pub fn voice_kept_local(&self) -> bool {
        self.settings.voice_local || !self.settings.speech_model.is_empty()
    }

    pub fn voice_stays_local(&self) -> bool {
        self.brain_reports_voice_local == Some(true)
    }

    pub fn display_label(&self) -> BuddyState {
        let base = if self.status == ConnectionStatus::Connected {
            self.label
        } else {
            BuddyState::Idle
        };
        if matches!(base, BuddyState::Idle | BuddyState::Listening) {
            if self.listening || self.live {
                BuddyState::Listening
            } else {
                BuddyState::Idle
            }
        } else {
            base
        }
    }

    pub fn is_menu_active(&self) -> bool {
        self.listening
            || self.live
            || matches!(
                self.label,
                BuddyState::Thinking | BuddyState::Working | BuddyState::Waiting
            )
    }

    pub fn recipients(&self, include_live: bool) -> Vec<String> {
        let mut out = Vec::new();
        let mut add = |name: Option<String>| {
            if let Some(n) = name
                && !n.is_empty()
                && !out.contains(&n)
            {
                out.push(n);
            }
        };
        let p = provider_by_name(&self.settings.provider);
        if let Some(company) = company_for_vendor(p.vendor) {
            if let Some(routed) = model_company(&self.settings.model)
                && routed != company
            {
                add(Some(format!("{company} ({routed} model)")));
            } else {
                add(Some(company.to_string()));
            }
        } else if p.name.eq_ignore_ascii_case("OpenCode") {
            add(Some("OpenCode".to_string()));
        } else if p.vendor == "openai-compatible" {
            add(remote_server_label(
                Some(&self.settings.custom_base_url),
                "model",
            ));
        } else if p.vendor == "ollama" {
            add(remote_server_label(
                self.env_defaults.get("FREEFALL_OLLAMA_BASE_URL").map(String::as_str),
                "Ollama",
            ));
        }
        if include_live && !self.voice_stays_local() {
            if let Some((vendor, _)) = self.settings.live_provider.split_once(':') {
                add(company_for_vendor(vendor).map(str::to_string));
            }
        }
        if self.has_key("OPENAI_API_KEY") {
            add(Some("OpenAI".to_string()));
        }
        out
    }

    pub fn shown_recipients(&self) -> Vec<String> {
        self.recipients(self.live || self.wants_live)
    }

    pub fn disclosure_accepted(&self) -> bool {
        self.settings.consent.covers(&self.shown_recipients())
    }

    pub fn disclosure_text(&self) -> String {
        let recipients = self.shown_recipients();
        let voice_local = self.voice_stays_local() || self.voice_kept_local();
        let memory_on = self.settings.memory_enabled;
        if recipients.is_empty() {
            let base = "Freefall reads your screen, your voice and the text of the app you are using on this computer only, while it is running.";
            if memory_on {
                format!(
                    "{base} Memory is on: your recent tasks and stated preferences stay on this computer in ~/.freefall."
                )
            } else {
                base.to_string()
            }
        } else {
            let names = format_list(&recipients);
            let base = if voice_local {
                format!(
                    "Freefall sends your screen and the text of the app you are using to {names}, while it is running. Your voice stays on this computer."
                )
            } else {
                format!(
                    "Freefall sends your screen, your voice and the text of the app you are using to {names}, while it is running."
                )
            };
            if memory_on {
                format!(
                    "{base} Memory is on: your requests also carry a short list of your recent tasks and stated preferences, kept only on this computer in ~/.freefall."
                )
            } else {
                base
            }
        }
    }

    pub fn disclosure_new_line(&self) -> Option<String> {
        self.settings.consent.accepted.as_ref()?;
        let unaccepted = self.settings.consent.unaccepted(&self.shown_recipients());
        if unaccepted.is_empty() {
            None
        } else {
            Some(format!("New since you last agreed: {}.", format_list(&unaccepted)))
        }
    }

    pub fn sending_text(&self) -> String {
        let recipients = self.recipients(self.live);
        let active = self.is_menu_active();
        let stays = if self.voice_stays_local() || self.voice_kept_local() {
            "; your voice stays on this computer"
        } else {
            ""
        };
        match self.settings.capture_mode {
            CaptureMode::Screen => {
                if recipients.is_empty() {
                    "Your screen, voice and app text stay on this computer".to_string()
                } else if self.voice_stays_local() || self.voice_kept_local() {
                    if active {
                        format!(
                            "Sending your screen and app text to {}{stays}",
                            format_list(&recipients)
                        )
                    } else {
                        format!(
                            "Shared with {} when you ask: your screen and app text{stays}",
                            format_list(&recipients)
                        )
                    }
                } else if active {
                    format!(
                        "Sending your screen, voice and app text to {}",
                        format_list(&recipients)
                    )
                } else {
                    format!(
                        "Shared with {} when you ask: your screen, voice and app text",
                        format_list(&recipients)
                    )
                }
            }
            CaptureMode::App => {
                if self.settings.private_app.trim().is_empty() {
                    return "Private mode: pick an app to share in Settings".to_string();
                }
                let app = self.settings.private_app.trim();
                if recipients.is_empty() {
                    format!("Private: only {app}, and it stays on this computer")
                } else if active {
                    format!(
                        "Private: sending only {app} to {}{stays}",
                        format_list(&recipients)
                    )
                } else {
                    format!(
                        "Private: {app} only, shared with {} when you ask{stays}",
                        format_list(&recipients)
                    )
                }
            }
        }
    }

    pub fn menu_bar_title(&self) -> String {
        let recipients = self.recipients(self.live);
        let active = self.is_menu_active();
        if self.settings.capture_mode == CaptureMode::App
            && self.settings.private_app.trim().is_empty()
        {
            return "Private: no app picked".to_string();
        }
        if recipients.is_empty() {
            return "Stays on this computer".to_string();
        }
        if !active {
            return format!("Shared with {} when you ask", format_list(&recipients));
        }
        let target = if self.settings.capture_mode == CaptureMode::Screen {
            "Screen"
        } else {
            self.settings.private_app.trim()
        };
        format!("{target} → {}", recipients.join(", "))
    }

    pub fn model_offer(&self) -> Option<ModelOffer> {
        let p = provider_by_name(&self.settings.provider);
        let needs_key = p.key_account.is_some_and(|acc| !self.has_key(acc));
        if !p.scripted() && !needs_key {
            return None;
        }
        // Offer any saved provider first
        for cand in PROVIDERS {
            if cand.scripted() {
                continue;
            }
            if let Some(acc) = cand.key_account
                && self.has_key(acc)
            {
                return Some(ModelOffer {
                    note: if p.scripted() {
                        format!(
                            "You are on the Demo model (plans only, never acts). Your {} key is ready.",
                            cand.name
                        )
                    } else {
                        format!(
                            "{} has no key saved yet. Switch to {} or paste a key in Settings.",
                            p.name, cand.name
                        )
                    },
                    title: format!("Use {}", cand.name),
                    provider: Some(cand.name.to_string()),
                });
            }
        }
        Some(ModelOffer {
            note: if p.scripted() {
                "You are on the Demo model. Pick a real model in Settings to get work done."
                    .to_string()
            } else {
                format!("{} needs an API key before it can run.", p.name)
            },
            title: "Open Settings".to_string(),
            provider: None,
        })
    }

    pub fn current_task(&self) -> Option<&TaskRecord> {
        self.tasks.iter().find(|t| t.state == "active")
    }

    pub fn recent_tasks(&self) -> Vec<&TaskRecord> {
        self.tasks
            .iter()
            .filter(|t| t.state != "active")
            .take(3)
            .collect()
    }

    pub fn upsert_task(
        &mut self,
        task_id: &str,
        title: String,
        state: String,
        notes: Option<Vec<String>>,
    ) {
        let run_key = format!("{}/{task_id}", self.brain_session.as_deref().unwrap_or(""));
        let now = now_epoch_secs();
        if let Some(existing) = self
            .tasks
            .iter_mut()
            .find(|t| t.run.as_deref() == Some(run_key.as_str()))
        {
            existing.state = state.clone();
            existing.title = title;
            if let Some(n) = notes {
                existing.notes = n;
            }
            if (state == "done" || state == "stopped") && existing.ended.is_none() {
                existing.ended = Some(now);
            }
        } else {
            let ended = (state == "done" || state == "stopped").then_some(now);
            let id = format!("{task_id}-{}", (now * 1000.0) as u64);
            self.tasks.insert(
                0,
                TaskRecord {
                    id,
                    run: Some(run_key),
                    title,
                    state,
                    started: now,
                    ended,
                    mode: self.effective_mode().as_str().to_string(),
                    notes: notes.unwrap_or_default(),
                    steps: Vec::new(),
                },
            );
        }
        self.save_history();
    }

    pub fn record_step(&mut self, step: Step) {
        let prefix = format!("{}/", self.brain_session.as_deref().unwrap_or(""));
        let Some(task) = self.tasks.iter_mut().find(|t| {
            t.state == "active"
                && t.run
                    .as_deref()
                    .is_some_and(|r| r.starts_with(prefix.as_str()))
        }) else {
            return;
        };
        if let Some(existing) = task.steps.iter_mut().find(|s| s.id == step.id) {
            *existing = step;
        } else {
            task.steps.push(step);
        }
        self.save_history();
    }

    pub fn apply_clock(
        &mut self,
        cmd_id: &str,
        obs: Option<f64>,
        net: Option<f64>,
        inf: Option<f64>,
        disp: Option<f64>,
        app: Option<f64>,
        fb: Option<f64>,
    ) {
        let prefix = format!("{}/", self.brain_session.as_deref().unwrap_or(""));
        for t in &mut self.tasks {
            if t.run
                .as_deref()
                .is_some_and(|r| r.starts_with(prefix.as_str()))
            {
                if let Some(s) = t.steps.iter_mut().find(|s| s.id == cmd_id) {
                    s.see = obs;
                    s.send = net;
                    s.think = inf;
                    s.act = disp;
                    s.app = app;
                    s.check = fb;
                    self.save_history();
                    return;
                }
            }
        }
    }

    pub fn diagnostic_report(&self) -> String {
        format!(
            "Freefall Linux GPUI {APP_VERSION}\nStatus: {:?}\nMode: {}\nProvider: {}\nCapture: {}\nBrain URL: {}\nWayland: {}\nDesktop: {}\nPermissions: input={}, screen={}, mic={}\n",
            self.status,
            self.settings.mode.as_str(),
            self.provider_spec(),
            self.settings.capture_mode.as_str(),
            self.settings.brain_url,
            std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "none".into()),
            std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "unknown".into()),
            self.permissions.input_control,
            self.permissions.screen_capture,
            self.permissions.microphone,
        )
    }
}

// =============================================================================
// Persistence & Environment Helpers
// =============================================================================

pub fn load_dotenv() -> HashMap<String, String> {
    let mut map = HashMap::new();
    for path in [
        PathBuf::from(".env"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../.env"),
    ] {
        if let Ok(content) = fs::read_to_string(&path) {
            for line in content.lines() {
                let t = line.trim();
                if t.is_empty() || t.starts_with('#') {
                    continue;
                }
                if let Some((k, v)) = t.split_once('=') {
                    map.insert(
                        k.trim().to_string(),
                        v.trim().trim_matches('"').trim_matches('\'').to_string(),
                    );
                }
            }
            break;
        }
    }
    for key in [
        "OPENAI_COMPATIBLE_API_KEY",
        "OPENROUTER_API_KEY",
        "OPENAI_API_KEY",
        "ANTHROPIC_API_KEY",
        "GEMINI_API_KEY",
        "DEEPSEEK_API_KEY",
        "FREEFALL_PROVIDER",
        "FREEFALL_OPENAI_COMPATIBLE_BASE_URL",
        "FREEFALL_OLLAMA_BASE_URL",
    ] {
        if let Ok(val) = std::env::var(key)
            && !val.trim().is_empty()
        {
            map.insert(key.to_string(), val);
        }
    }
    map
}

fn load_keys(env_defaults: &HashMap<String, String>) -> HashMap<String, String> {
    let mut keys: HashMap<String, String> = fs::read_to_string(config_dir().join("keys.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    for acc in key_accounts() {
        if !keys.contains_key(acc)
            && let Some(val) = env_defaults.get(acc)
            && !val.trim().is_empty()
        {
            keys.insert(acc.to_string(), val.clone());
        }
    }
    keys
}

fn load_history() -> Vec<TaskRecord> {
    fs::read_to_string(data_dir().join("history.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn load_memory() -> MemoryContents {
    fs::read_to_string(freefall_dot_dir().join("memory.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn detect_microphones() -> Vec<(String, String)> {
    let Ok(out) = std::process::Command::new("pactl")
        .args(["list", "short", "sources"])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut devices = Vec::new();
    for line in text.lines() {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() >= 2 {
            let name = cols[1].trim();
            if name.ends_with(".monitor") {
                continue;
            }
            let friendly = name
                .trim_start_matches("alsa_input.")
                .replace('_', " ")
                .replace('.', " ");
            devices.push((name.to_string(), friendly));
        }
    }
    devices
}

pub fn detect_installed_local_speech_model() -> Option<&'static str> {
    let root = std::env::var_os("FREEFALL_MODELS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| freefall_dot_dir().join("models"));
    for (spec, folder, marker) in [
        ("parakeet:v3", "parakeet-tdt-0.6b-v3-int8", "encoder-model.int8.onnx"),
        ("whisper:turbo", "whisper-large-v3-turbo-quantized", "encoder_model_quantized.onnx"),
        ("whisper:small", "whisper-small-quantized", "encoder_model_quantized.onnx"),
        ("canary:180m-flash", "canary-180m-flash-mix", "encoder-model.mix.onnx"),
    ] {
        if root.join(folder).join(marker).is_file() {
            return Some(spec);
        }
    }
    None
}

pub fn detect_running_apps() -> Vec<String> {
    if let Ok(out) = std::process::Command::new("niri")
        .args(["msg", "-j", "windows"])
        .output()
        && out.status.success()
        && let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout)
        && let Some(arr) = val.as_array()
    {
        let mut names: Vec<String> = arr
            .iter()
            .filter_map(|w| {
                w.get("app_id")
                    .and_then(|v| v.as_str())
                    .or_else(|| w.get("title").and_then(|v| v.as_str()))
            })
            .filter(|s| !s.is_empty() && !s.contains("freefall"))
            .map(str::to_string)
            .collect();
        names.sort_by_key(|s| s.to_ascii_lowercase());
        names.dedup();
        return names;
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_state(provider: &str, mode: InputMode, drive_consent: bool) -> AppState {
        let mut s = AppState::sample_for_shot();
        s.persist_enabled = false;
        s.settings.provider = provider.to_string();
        s.settings.mode = mode;
        s.settings.drive_consent = drive_consent;
        s
    }

    #[test]
    fn drive_consent_defaults_enabled_on_linux() {
        let defaults = PersistedSettings::default();
        assert!(
            defaults.drive_consent,
            "Linux default settings must allow Drive mode so clicks are not blocked"
        );
    }

    #[test]
    fn selecting_drive_mode_unlocks_and_activates_drive() {
        let mut state = test_state("OpenCode", InputMode::Background, false);
        assert_eq!(state.effective_mode(), InputMode::Background);

        let changed = state.select_mode(InputMode::Drive);
        assert!(changed);
        assert!(state.settings.drive_consent);
        assert_eq!(state.settings.mode, InputMode::Drive);
        assert_eq!(state.effective_mode(), InputMode::Drive);
    }

    #[test]
    fn revoking_drive_consent_falls_back_and_reselecting_reunlocks() {
        let mut state = test_state("OpenCode", InputMode::Drive, true);
        assert_eq!(state.effective_mode(), InputMode::Drive);

        state.set_drive_consent(false);
        assert!(!state.settings.drive_consent);
        assert_eq!(state.settings.mode, InputMode::Background);
        assert_eq!(state.effective_mode(), InputMode::Background);

        // User explicitly clicks Drive again: must not stay stuck/blocked.
        assert!(state.select_mode(InputMode::Drive));
        assert!(state.settings.drive_consent);
        assert_eq!(state.settings.mode, InputMode::Drive);
        assert_eq!(state.effective_mode(), InputMode::Drive);
    }

    #[test]
    fn demo_provider_keeps_dry_run_safety_even_when_drive_selected() {
        let mut state = test_state("Demo", InputMode::Background, false);
        state.select_mode(InputMode::Drive);
        assert_eq!(state.effective_mode(), InputMode::DryRun);
        state.select_mode(InputMode::Guide);
        assert_eq!(state.effective_mode(), InputMode::Guide);
    }

    #[test]
    fn persisted_settings_roundtrip_preserves_drive_mode() {
        let mut cfg = PersistedSettings::default();
        cfg.mode = InputMode::Drive;
        cfg.drive_consent = true;
        let json = serde_json::to_string(&cfg).expect("serialize settings");
        let parsed: PersistedSettings = serde_json::from_str(&json).expect("deserialize settings");
        assert_eq!(parsed.mode, InputMode::Drive);
        assert!(parsed.drive_consent);
    }
}
