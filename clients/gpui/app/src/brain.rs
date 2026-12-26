//! Real Freefall Brain process manager, WebSocket v1 session client, Wayland
//! screen frame streamer, PipeWire 24 kHz live microphone streamer, local TTS,
//! speech-model installer, and agent CLI detector.
//!
//! Speaks the exact protocol v1 (`protocol/freefall-protocol.v1.json`) to
//! `python -m freefall.cli serve` with HMAC-SHA256 mutual owner proof.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tungstenite::Message;

use crate::input_linux::{ActionCmd, execute_actions, parse_action_line};
use crate::state::{
    OPENCODE_BASE_URL, SpeechModelState, extract_host, is_loopback_host,
};
use crate::theme::{CaptureMode, InputMode};

const MEDIA_SCREEN_FRAME: u8 = 1;
const MEDIA_AUDIO_IN: u8 = 2;
const MEDIA_VOICE_OUT: u8 = 3;

/// Commands sent from the GPUI main thread to the background brain session.
#[derive(Clone, Debug)]
pub enum UiToBrain {
    SendText { text: String, replay: bool },
    StartAudio { mic_uid: Option<String> },
    StopAudio,
    ConfirmReply { confirm_id: String, approved: bool },
    UserStop { scope: String },
    SetLive { on: bool, provider: String, speak: bool },
    SetMemory(String),
    InsertAnswer(String),
    DrawEvent { kind: String, ids: Vec<String>, by: String },
    UpdateSettings { confirm_countdown: f64, speak_live: bool },
    Close,
}

/// Events sent from the background brain session to the GPUI main thread.
#[derive(Clone, Debug)]
pub enum BrainEvent {
    Connecting(String),
    Connected {
        session_id: String,
        provider: Option<String>,
        decider: Option<String>,
        stt: Option<String>,
        voice_local: Option<bool>,
        screen_local: Option<bool>,
    },
    Disconnected(String),
    LabelUpdated {
        label: String,
        detail: Option<String>,
    },
    Say(String),
    Error {
        code: String,
        message: String,
    },
    TaskUpdated {
        task_id: String,
        title: String,
        state: String,
        notes: Option<Vec<String>>,
    },
    CommandExecuted {
        cmd_id: String,
        line: String,
        ok: bool,
        via: String,
        error: Option<String>,
        waited_ms: Option<f64>,
    },
    SafetyVerdict {
        cmd_id: String,
        outcome: String,
        reason: String,
    },
    ClockReport {
        cmd_id: String,
        obs: Option<f64>,
        net: Option<f64>,
        inf: Option<f64>,
        disp: Option<f64>,
        app: Option<f64>,
        fb: Option<f64>,
    },
    ConfirmRequest {
        confirm_id: String,
        summary: String,
        countdown: f32,
    },
    DrawLine {
        line: String,
        scale_x: f32,
        scale_y: f32,
    },
    InkDraw {
        shape: String,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        end_x: Option<f32>,
        end_y: Option<f32>,
        text: Option<String>,
        color: Option<String>,
    },
    FlyTo {
        x: f32,
        y: f32,
        ripple: bool,
        hold_secs: Option<f32>,
    },
    LiveState {
        on: bool,
        provider: Option<String>,
        fps: Option<f64>,
        error: Option<String>,
    },
    LiveTranscript {
        role: String,
        text: String,
        is_final: bool,
    },
    MicLevel(f32),
    ClearDrawings,
}

#[derive(Clone, Debug)]
pub struct SessionLaunchConfig {
    pub brain_url: String,
    pub auto_start_brain: bool,
    pub provider_name: String,
    pub provider_spec: String,
    pub custom_base_url: String,
    pub keys: HashMap<String, String>,
    pub mode: InputMode,
    pub drive_consent: bool,
    pub capture_mode: CaptureMode,
    pub target_app: Option<String>,
    pub confirmations: bool,
    pub confirm_countdown: f64,
    pub drawings_visible: bool,
    pub voice_local: bool,
    pub voice_language: String,
    pub speech_model: String,
    pub speak_live: bool,
    pub blank_frames: bool,
    pub memory_context: String,
    pub screen_w: u32,
    pub screen_h: u32,
}

pub struct BrainHandle {
    pub tx: Sender<UiToBrain>,
    pub rx: Receiver<BrainEvent>,
    alive: Arc<AtomicBool>,
}

impl BrainHandle {
    pub fn start(cfg: SessionLaunchConfig) -> Self {
        let (ui_tx, ui_rx) = mpsc::channel::<UiToBrain>();
        let (ev_tx, ev_rx) = mpsc::channel::<BrainEvent>();
        let alive = Arc::new(AtomicBool::new(true));
        let alive_bg = alive.clone();

        std::thread::spawn(move || {
            run_session_thread(cfg, ui_rx, ev_tx, alive_bg);
        });

        Self {
            tx: ui_tx,
            rx: ev_rx,
            alive,
        }
    }

    pub fn send(&self, cmd: UiToBrain) {
        let _ = self.tx.send(cmd);
    }

    pub fn close(&self) {
        self.alive.store(false, Ordering::SeqCst);
        let _ = self.tx.send(UiToBrain::Close);
    }
}

impl Drop for BrainHandle {
    fn drop(&mut self) {
        self.close();
    }
}

// =============================================================================
// Python Brain Discovery & Owner Proof
// =============================================================================

pub fn find_python_bin() -> PathBuf {
    let manifest_venv = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../.venv/bin/python");
    if manifest_venv.is_file() {
        return manifest_venv;
    }
    let cwd_venv = PathBuf::from(".venv/bin/python");
    if cwd_venv.is_file() {
        return cwd_venv;
    }
    PathBuf::from("python3")
}

fn random_hex_32() -> String {
    let mut bytes = [0u8; 32];
    let _ = getrandom::fill(&mut bytes);
    let mut out = String::with_capacity(64);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Pure-Rust SHA-256 + HMAC-SHA256 matching `clients/core/src/owner.rs` and `server/__init__.py`.
fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, b) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, val) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(val);
        }
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn hmac_sha256_hex(key: &[u8], msg: &[u8]) -> String {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&sha256(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let mut inner = Vec::with_capacity(64 + msg.len());
    inner.extend_from_slice(&ipad);
    inner.extend_from_slice(msg);
    let inner_hash = sha256(&inner);
    let mut outer = Vec::with_capacity(96);
    outer.extend_from_slice(&opad);
    outer.extend_from_slice(&inner_hash);
    let digest = sha256(&outer);
    let mut hex = String::with_capacity(64);
    for b in digest {
        hex.push_str(&format!("{b:02x}"));
    }
    hex
}

fn owner_proof(token: &str, role: &str, nonce: &str) -> String {
    let msg = format!("{role}{nonce}");
    hmac_sha256_hex(token.as_bytes(), msg.as_bytes())
}

fn parse_local_port(url: &str) -> Option<(String, u16)> {
    let host = extract_host(url)?;
    if !is_loopback_host(&host) {
        return None;
    }
    let after = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let authority = after.split('/').next()?;
    let port = authority
        .rsplit_once(':')
        .and_then(|(_, p)| p.parse::<u16>().ok())
        .unwrap_or(8765);
    Some(("127.0.0.1".to_string(), port))
}

fn find_free_port(start: u16) -> Option<u16> {
    for p in start..=start.saturating_add(12) {
        let addr: SocketAddr = ([127, 0, 0, 1], p).into();
        if TcpStream::connect_timeout(&addr, Duration::from_millis(80)).is_err() {
            return Some(p);
        }
    }
    None
}

fn needs_opencode_bridge(cfg: &SessionLaunchConfig) -> bool {
    cfg.provider_name.eq_ignore_ascii_case("OpenCode")
        || cfg
            .custom_base_url
            .to_ascii_lowercase()
            .contains("opencode.ai")
}

/// Lightweight loopback HTTP/SSE proxy that injects the required OpenCode Zen/Go
/// headers (`x-opencode-session`, `x-opencode-request`, `x-opencode-client`,
/// `User-Agent`) and lifts `max_tokens` for reasoning models so Freefall's
/// standard `openai_compatible` provider works seamlessly with `opencode.ai/zen/go/v1`.
fn spawn_opencode_bridge(upstream_base: &str, port: u16) -> Result<Child, String> {
    let py = find_python_bin();
    let script = r#"
import http.server, json, os, sys, threading, uuid
import httpx

def _watch_parent():
    try:
        while sys.stdin.buffer.read(1):
            pass
    except Exception:
        pass
    os._exit(0)
threading.Thread(target=_watch_parent, daemon=True).start()

UPSTREAM = sys.argv[1].rstrip("/")
PORT = int(sys.argv[2])
SESSION_ID = f"ses_{uuid.uuid4().hex[:16]}"
CLIENT = httpx.Client(timeout=httpx.Timeout(connect=15.0, read=120.0, write=30.0, pool=15.0))
REASONING_PREFIXES = ("deepseek-", "qwen", "glm-", "kimi-", "minimax-")

class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def log_message(self, fmt, *args):
        pass

    def _forward(self, method):
        length = int(self.headers.get("content-length") or "0")
        raw_body = self.rfile.read(length) if length > 0 else b""
        path = self.path
        if path.startswith("/v1/"):
            path = path[3:]
        target = UPSTREAM + path

        headers = {
            "User-Agent": "opencode/1.0",
            "x-opencode-session": SESSION_ID,
            "x-opencode-request": f"req_{uuid.uuid4().hex[:12]}",
            "x-opencode-client": "desktop",
        }
        auth = self.headers.get("authorization")
        if auth:
            headers["Authorization"] = auth
        ctype = self.headers.get("content-type")
        if ctype:
            headers["Content-Type"] = ctype

        body = raw_body
        if method == "POST" and raw_body:
            try:
                data = json.loads(raw_body)
                model = str(data.get("model") or "").lower()
                if model.startswith(REASONING_PREFIXES):
                    mt = int(data.get("max_tokens") or 600)
                    if mt < 1400:
                        data["max_tokens"] = 1400
                body = json.dumps(data).encode("utf-8")
            except Exception:
                pass

        try:
            with CLIENT.stream(method, target, headers=headers, content=body if method != "GET" else None) as resp:
                self.send_response(resp.status_code)
                out_ct = resp.headers.get("content-type", "application/json")
                self.send_header("Content-Type", out_ct)
                self.send_header("Cache-Control", "no-cache")
                self.send_header("Connection", "close")
                self.end_headers()
                for chunk in resp.iter_raw():
                    if chunk:
                        self.wfile.write(chunk)
                        self.wfile.flush()
        except Exception as exc:
            err = json.dumps({"error": {"message": f"OpenCode bridge error: {exc}"}}).encode()
            self.send_response(502)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(err)))
            self.send_header("Connection", "close")
            self.end_headers()
            self.wfile.write(err)
            self.wfile.flush()

    def do_GET(self):
        self._forward("GET")

    def do_POST(self):
        self._forward("POST")

srv = http.server.ThreadingHTTPServer(("127.0.0.1", PORT), Handler)
srv.serve_forever()
"#;

    let mut cmd = Command::new(&py);
    cmd.args(["-u", "-c", script, upstream_base, &port.to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd.spawn()
        .map_err(|e| format!("Could not start OpenCode bridge: {e}"))
}

fn spawn_local_brain(
    cfg: &SessionLaunchConfig,
    port: u16,
    owner_token: &str,
    effective_base_url: Option<&str>,
) -> Result<Child, String> {
    let py = find_python_bin();
    let mut cmd = Command::new(&py);
    cmd.args([
        "-u",
        "-m",
        "freefall.cli",
        "serve",
        "--host",
        "127.0.0.1",
        "--port",
        &port.to_string(),
        "--app-provider",
        &cfg.provider_spec,
    ]);
    if !cfg.speech_model.is_empty() {
        cmd.args(["--stt", &cfg.speech_model]);
        cmd.env("FREEFALL_STT", &cfg.speech_model);
    } else if cfg.voice_local {
        cmd.args(["--stt", "whisper-local"]);
        cmd.env("FREEFALL_STT", "whisper-local");
    }
    if !cfg.voice_language.is_empty() {
        cmd.args(["--stt-language", &cfg.voice_language]);
        cmd.env("FREEFALL_STT_LANGUAGE", &cfg.voice_language);
    }
    // Avoid failing safety checks on default OpenAI decider when user has no OpenAI API key.
    if !cfg
        .keys
        .get("OPENAI_API_KEY")
        .is_some_and(|v| !v.trim().is_empty())
    {
        cmd.args(["--decider", "local"]);
    }

    // Inherit environment cleanly, injecting owner token + configured keys
    cmd.env("FREEFALL_OWNER_TOKEN", owner_token);
    cmd.env("FREEFALL_EXIT_WITH_APP", "1");
    cmd.env("PYTHONUNBUFFERED", "1");
    cmd.env("FREEFALL_PROVIDER", &cfg.provider_spec);
    if let Some(base) = effective_base_url {
        cmd.env("FREEFALL_OPENAI_COMPATIBLE_BASE_URL", base);
    } else if !cfg.custom_base_url.trim().is_empty() {
        cmd.env("FREEFALL_OPENAI_COMPATIBLE_BASE_URL", cfg.custom_base_url.trim());
    }
    let mut passed_keys = Vec::new();
    for (k, v) in &cfg.keys {
        if !v.trim().is_empty() {
            cmd.env(k, v.trim());
            passed_keys.push(k.as_str());
        }
    }
    passed_keys.sort();
    cmd.env("FREEFALL_APP_KEYS", passed_keys.join(","));

    cmd.stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    cmd.spawn()
        .map_err(|e| format!("Could not start local brain ({}): {e}", py.display()))
}

// =============================================================================
// Screen Capture (Wayland grim -> JPEG 1280px)
// =============================================================================

struct CapturedJpeg {
    jpeg: Vec<u8>,
    shot_w: u32,
    shot_h: u32,
    orig_w: u32,
    orig_h: u32,
}

fn capture_screen_jpeg(blank: bool, screen_w: u32, screen_h: u32) -> Option<CapturedJpeg> {
    let py = find_python_bin();
    let script = if blank {
        r#"
import io, struct, sys
from PIL import Image
w, h = int(sys.argv[1]), int(sys.argv[2])
sw = min(w, 1280)
sh = max(1, round(h * (sw / max(1, w))))
img = Image.new("RGB", (sw, sh), (48, 50, 58))
buf = io.BytesIO()
img.save(buf, format="JPEG", quality=75)
data = buf.getvalue()
sys.stdout.buffer.write(struct.pack(">IIII", sw, sh, w, h) + data)
"#
    } else {
        r#"
import io, struct, subprocess, sys
from PIL import Image
try:
    png = subprocess.check_output(["grim", "-o", "eDP-1", "-"], timeout=4, stderr=subprocess.DEVNULL)
except Exception:
    png = subprocess.check_output(["grim", "-"], timeout=4, stderr=subprocess.DEVNULL)
img = Image.open(io.BytesIO(png)).convert("RGB")
ow, oh = img.size
if ow > 1280:
    nh = max(1, round(oh * (1280 / ow)))
    img = img.resize((1280, nh), Image.Resampling.LANCZOS)
sw, sh = img.size
buf = io.BytesIO()
img.save(buf, format="JPEG", quality=78)
data = buf.getvalue()
sys.stdout.buffer.write(struct.pack(">IIII", sw, sh, ow, oh) + data)
"#
    };
    let out = Command::new(&py)
        .arg("-c")
        .arg(script)
        .arg(screen_w.max(640).to_string())
        .arg(screen_h.max(480).to_string())
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.len() <= 16 {
        return None;
    }
    let b = &out.stdout;
    let shot_w = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
    let shot_h = u32::from_be_bytes([b[4], b[5], b[6], b[7]]);
    let orig_w = u32::from_be_bytes([b[8], b[9], b[10], b[11]]);
    let orig_h = u32::from_be_bytes([b[12], b[13], b[14], b[15]]);
    Some(CapturedJpeg {
        jpeg: b[16..].to_vec(),
        shot_w,
        shot_h,
        orig_w,
        orig_h,
    })
}

fn encode_media(kind: u8, ts: f64, seq: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(13 + payload.len());
    out.push(kind);
    out.extend_from_slice(&ts.to_be_bytes());
    out.extend_from_slice(&seq.to_be_bytes());
    out.extend_from_slice(payload);
    out
}

// =============================================================================
// Live PipeWire 24 kHz Mic Streamer
// =============================================================================

struct MicRecorder {
    child: Child,
    pcm_rx: Receiver<(Vec<u8>, f32)>,
}

impl MicRecorder {
    fn start(mic_uid: Option<&str>) -> Result<Self, String> {
        let mut cmd = Command::new("pw-record");
        // `--raw` is CRITICAL: without it pw-record emits a Sun `.snd` header and BIG-ENDIAN PCM16!
        cmd.args([
            "--raw",
            "--format",
            "s16",
            "--rate",
            "24000",
            "--channels",
            "1",
        ]);
        if let Some(target) = mic_uid
            && !target.is_empty()
        {
            cmd.args(["--target", target]);
        }
        cmd.arg("-")
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Microphone unavailable (pw-record): {e}"))?;
        let mut stdout = child.stdout.take().ok_or("No mic stdout")?;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            // 24 kHz mono s16 LE = 48000 bytes/sec -> 40ms chunk = 1920 bytes.
            // Keep 1-byte carry so every emitted frame is strictly even-aligned (valid PCM16).
            let mut buf = [0u8; 1920];
            let mut carry: Option<u8> = None;
            loop {
                match stdout.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let mut chunk = Vec::with_capacity(n + 1);
                        if let Some(b) = carry.take() {
                            chunk.push(b);
                        }
                        chunk.extend_from_slice(&buf[..n]);
                        if chunk.len() % 2 == 1 {
                            carry = chunk.pop();
                        }
                        if chunk.is_empty() {
                            continue;
                        }
                        let mut sum_sq = 0.0_f64;
                        let samples = chunk.len() / 2;
                        for pair in chunk.chunks_exact(2) {
                            let s = i16::from_le_bytes([pair[0], pair[1]]) as f64 / 32768.0;
                            sum_sq += s * s;
                        }
                        let rms = if samples > 0 {
                            (sum_sq / samples as f64).sqrt() as f32
                        } else {
                            0.0
                        };
                        let level = (rms * 5.0).clamp(0.0, 1.0);
                        if tx.send((chunk, level)).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        Ok(Self { child, pcm_rx: rx })
    }

    fn stop_and_drain(mut self) -> Vec<Vec<u8>> {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let mut tail = Vec::new();
        let deadline = Instant::now() + Duration::from_millis(80);
        while Instant::now() < deadline {
            match self.pcm_rx.try_recv() {
                Ok((pcm, _)) => tail.push(pcm),
                Err(mpsc::TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(5)),
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        }
        while let Ok((pcm, _)) = self.pcm_rx.try_recv() {
            tail.push(pcm);
        }
        tail
    }

    fn stop(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// =============================================================================
// Main Session Loop
// =============================================================================

fn drain_child_stderr_to_log(child: &mut Option<Child>) {
    let Some(ch) = child.as_mut() else {
        return;
    };
    let Some(stderr) = ch.stderr.take() else {
        return;
    };
    std::thread::spawn(move || {
        let log_dir = crate::state::data_dir();
        let _ = std::fs::create_dir_all(&log_dir);
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_dir.join("brain.log"))
            .ok();
        let mut reader = BufReader::new(stderr);
        let mut line = String::new();
        while let Ok(n) = reader.read_line(&mut line) {
            if n == 0 {
                break;
            }
            if let Some(f) = file.as_mut() {
                let _ = f.write_all(line.as_bytes());
                let _ = f.flush();
            }
            line.clear();
        }
    });
}

fn query_frontmost_app() -> Option<String> {
    let out = Command::new("niri")
        .args(["msg", "-j", "focused-window"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let val: Value = serde_json::from_slice(&out.stdout).ok()?;
    val.get("app_id")
        .and_then(Value::as_str)
        .or_else(|| val.get("title").and_then(Value::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(128).collect())
}

fn send_client_state(
    ws: &mut tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<TcpStream>>,
    session_id: &Option<String>,
    ts: f64,
    make_id: &mut dyn FnMut() -> String,
    drive_consent: bool,
) {
    let mut data = json!({
        "held": [],
        "drive_consent": drive_consent,
    });
    if let Some(app) = query_frontmost_app() {
        data["frontmost_app"] = json!(app);
    }
    let msg = json!({
        "type": "client.state",
        "id": make_id(),
        "session": session_id,
        "ts": ts,
        "data": data,
    });
    let _ = ws.send(Message::Text(msg.to_string().into()));
}

fn build_session_create_data(
    cfg: &SessionLaunchConfig,
    nonce: Option<&str>,
    app_proof: Option<&str>,
) -> Value {
    let mut caps = vec!["draw", "live", "voice.out"];
    if cfg.drawings_visible && cfg.capture_mode == CaptureMode::Screen {
        caps.push("draw.visible");
    }
    let modes = if cfg.mode == InputMode::DryRun {
        vec!["dry-run"]
    } else {
        vec!["dry-run", cfg.mode.as_str()]
    };

    let mut create_data = json!({
        "client": "freefall-linux/0.3",
        "platform": "linux",
        "displays": [{
            "id": 1,
            "width_pt": cfg.screen_w as f64,
            "height_pt": cfg.screen_h as f64,
            "scale": 1.0,
            "origin": [0.0, 0.0],
        }],
        "modes": modes,
        "mode": cfg.mode.as_str(),
        "input_backend": "uinput+wtype",
        "capture": cfg.capture_mode.as_str(),
        "confirmations": cfg.confirmations,
        "drive_consent": cfg.drive_consent,
        "capabilities": caps,
    });
    if let Some(app) = &cfg.target_app
        && !app.is_empty()
    {
        create_data["target_app"] = json!(app);
    }
    if let (Some(n), Some(p)) = (nonce, app_proof) {
        create_data["owner_nonce"] = json!(n);
        create_data["owner_proof"] = json!(p);
    }
    create_data
}

fn run_session_thread(
    cfg: SessionLaunchConfig,
    ui_rx: Receiver<UiToBrain>,
    ev_tx: Sender<BrainEvent>,
    alive: Arc<AtomicBool>,
) {
    let mut child_brain: Option<Child> = None;
    let mut child_proxy: Option<Child> = None;
    let mut owner_token: Option<String> = None;
    let mut ws_url = cfg.brain_url.clone();

    if cfg.auto_start_brain
        && let Some((host, asked_port)) = parse_local_port(&cfg.brain_url)
    {
        let _ = ev_tx.send(BrainEvent::Connecting("Starting the brain".to_string()));
        let Some(port) = find_free_port(asked_port) else {
            let _ = ev_tx.send(BrainEvent::Disconnected(format!(
                "Port {asked_port} and the next 12 ports are in use."
            )));
            return;
        };

        // Start loopback OpenCode header/streaming bridge if targeting opencode.ai
        let mut effective_base_url: Option<String> = None;
        if needs_opencode_bridge(&cfg) {
            let upstream = if cfg.custom_base_url.trim().is_empty() {
                OPENCODE_BASE_URL.to_string()
            } else {
                cfg.custom_base_url.trim().trim_end_matches('/').to_string()
            };
            if let Some(proxy_port) = find_free_port(18765) {
                if let Ok(pchild) = spawn_opencode_bridge(&upstream, proxy_port) {
                    child_proxy = Some(pchild);
                    let paddr: SocketAddr = ([127, 0, 0, 1], proxy_port).into();
                    let pdead = Instant::now() + Duration::from_secs(3);
                    while Instant::now() < pdead {
                        if TcpStream::connect_timeout(&paddr, Duration::from_millis(60)).is_ok() {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(40));
                    }
                    effective_base_url = Some(format!("http://127.0.0.1:{proxy_port}/v1"));
                }
            }
        }

        let token = random_hex_32();
        match spawn_local_brain(&cfg, port, &token, effective_base_url.as_deref()) {
            Ok(child) => {
                child_brain = Some(child);
                owner_token = Some(token);
                ws_url = format!("ws://{host}:{port}/v1/session");
            }
            Err(why) => {
                cleanup_child(child_proxy);
                let _ = ev_tx.send(BrainEvent::Disconnected(why));
                return;
            }
        }
        // Wait up to 9s for local brain TCP port to accept connections
        let deadline = Instant::now() + Duration::from_secs(9);
        let addr: SocketAddr = ([127, 0, 0, 1], port).into();
        let mut ready = false;
        while Instant::now() < deadline && alive.load(Ordering::SeqCst) {
            if TcpStream::connect_timeout(&addr, Duration::from_millis(120)).is_ok() {
                ready = true;
                break;
            }
            if let Some(ch) = child_brain.as_mut()
                && let Ok(Some(status)) = ch.try_wait()
            {
                let mut err_txt = String::new();
                if let Some(mut se) = ch.stderr.take() {
                    let _ = se.read_to_string(&mut err_txt);
                }
                let last = err_txt
                    .lines()
                    .rev()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or("brain exited unexpectedly");
                let _ = ev_tx.send(BrainEvent::Disconnected(format!(
                    "The brain stopped ({status}): {}",
                    last.chars().take(160).collect::<String>()
                )));
                return;
            }
            std::thread::sleep(Duration::from_millis(120));
        }
        if !ready {
            cleanup_child(child_brain);
            cleanup_child(child_proxy);
            let _ = ev_tx.send(BrainEvent::Disconnected(
                "Timed out waiting for the local brain to start.".to_string(),
            ));
            return;
        }
        // Drain brain stderr asynchronously into `~/.local/share/freefall/brain.log`
        // so the 64 KB pipe buffer can never block the brain process.
        drain_child_stderr_to_log(&mut child_brain);
    }

    let _ = ev_tx.send(BrainEvent::Connecting(format!("Connecting to {ws_url}")));

    let Ok((mut ws, _)) = tungstenite::connect(ws_url.as_str()) else {
        cleanup_child(child_brain);
        cleanup_child(child_proxy);
        let _ = ev_tx.send(BrainEvent::Disconnected(format!(
            "Could not connect to brain at {ws_url}"
        )));
        return;
    };

    if let tungstenite::stream::MaybeTlsStream::Plain(tcp) = ws.get_ref() {
        let _ = tcp.set_read_timeout(Some(Duration::from_millis(25)));
    }

    let started = Instant::now();
    let ts_now = || started.elapsed().as_secs_f64();
    let mut evt_counter = 0u64;
    let mut make_id = || {
        evt_counter += 1;
        format!("evt_lnx_{evt_counter:08}")
    };

    // Send `session.create`
    let nonce = owner_token.as_ref().map(|_| random_hex_32());
    let app_proof = match (&owner_token, &nonce) {
        (Some(tok), Some(n)) => Some(owner_proof(tok, "freefall owner app\n", n)),
        _ => None,
    };
    let expected_brain_proof = match (&owner_token, &nonce) {
        (Some(tok), Some(n)) => Some(owner_proof(tok, "freefall owner brain\n", n)),
        _ => None,
    };

    let create_data = build_session_create_data(&cfg, nonce.as_deref(), app_proof.as_deref());

    let create_env = json!({
        "type": "session.create",
        "id": make_id(),
        "ts": ts_now(),
        "data": create_data,
    });
    if ws.send(Message::Text(create_env.to_string().into())).is_err() {
        cleanup_child(child_brain);
        cleanup_child(child_proxy);
        let _ = ev_tx.send(BrainEvent::Disconnected("Failed to send session.create".to_string()));
        return;
    }

    let mut session_id: Option<String> = None;
    let mut verified = owner_token.is_none();
    let mut frame_seq = 0u32;
    let mut audio_seq = 0u32;
    let mut last_frame_at = Instant::now() - Duration::from_secs(10);
    let mut last_scale = (1.0_f32, 1.0_f32);
    let mut mic: Option<MicRecorder> = None;
    let mut pending_audio: Vec<Vec<u8>> = Vec::new();
    let mut pending_audio_end = false;
    let mut active_task = false;
    let mut live_on = false;
    let mut speak_live = cfg.speak_live;
    let mut confirm_countdown = cfg.confirm_countdown;
    let mut voice_player: Option<Child> = None;

    let send_frame = |ws: &mut tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<TcpStream>>,
                      frame_seq: &mut u32,
                      last_scale: &mut (f32, f32),
                      session_id: &Option<String>,
                      make_id: &mut dyn FnMut() -> String| {
        if let Some(shot) = capture_screen_jpeg(cfg.blank_frames, cfg.screen_w, cfg.screen_h) {
            *frame_seq += 1;
            let seq = *frame_seq;
            let captured_ts = ts_now();
            *last_scale = (
                shot.orig_w as f32 / shot.shot_w.max(1) as f32,
                shot.orig_h as f32 / shot.shot_h.max(1) as f32,
            );
            let bin = encode_media(MEDIA_SCREEN_FRAME, captured_ts, seq, &shot.jpeg);
            let _ = ws.send(Message::Binary(bin.into()));
            let meta = json!({
                "type": "media.frame.meta",
                "id": make_id(),
                "session": session_id,
                "ts": ts_now(),
                "data": {
                    "seq": seq,
                    "width": shot.shot_w,
                    "height": shot.shot_h,
                    "display": 1,
                    "scale": 1.0,
                    "captured": captured_ts,
                }
            });
            let _ = ws.send(Message::Text(meta.to_string().into()));
        }
    };

    while alive.load(Ordering::SeqCst) {
        // 1. Drain UI commands
        while let Ok(cmd) = ui_rx.try_recv() {
            match cmd {
                UiToBrain::Close => {
                    alive.store(false, Ordering::SeqCst);
                    break;
                }
                UiToBrain::SendText { text, replay } => {
                    if verified {
                        send_frame(&mut ws, &mut frame_seq, &mut last_scale, &session_id, &mut make_id);
                        last_frame_at = Instant::now();
                        active_task = true;
                        let msg = json!({
                            "type": "input.text.append",
                            "id": make_id(),
                            "session": session_id,
                            "ts": ts_now(),
                            "data": {
                                "text": text,
                                "replay": replay,
                            }
                        });
                        let _ = ws.send(Message::Text(msg.to_string().into()));
                    }
                }
                UiToBrain::StartAudio { mic_uid } => {
                    if mic.is_none() {
                        match MicRecorder::start(mic_uid.as_deref()) {
                            Ok(rec) => mic = Some(rec),
                            Err(err) => {
                                let _ = ev_tx.send(BrainEvent::Error {
                                    code: "mic".to_string(),
                                    message: err,
                                });
                            }
                        }
                    }
                }
                UiToBrain::StopAudio => {
                    if let Some(rec) = mic.take() {
                        let tail = rec.stop_and_drain();
                        let _ = ev_tx.send(BrainEvent::MicLevel(0.0));
                        for pcm in tail {
                            if verified {
                                audio_seq += 1;
                                let bin = encode_media(MEDIA_AUDIO_IN, ts_now(), audio_seq, &pcm);
                                let _ = ws.send(Message::Binary(bin.into()));
                            } else if pending_audio.len() < 500 {
                                pending_audio.push(pcm);
                            }
                        }
                        if !live_on {
                            if verified {
                                send_frame(&mut ws, &mut frame_seq, &mut last_scale, &session_id, &mut make_id);
                                last_frame_at = Instant::now();
                                let msg = json!({
                                    "type": "input.audio.end",
                                    "id": make_id(),
                                    "session": session_id,
                                    "ts": ts_now(),
                                    "data": {}
                                });
                                let _ = ws.send(Message::Text(msg.to_string().into()));
                            } else {
                                pending_audio_end = true;
                            }
                        }
                    }
                }
                UiToBrain::ConfirmReply { confirm_id, approved } => {
                    let msg = json!({
                        "type": "confirm.reply",
                        "id": make_id(),
                        "session": session_id,
                        "ts": ts_now(),
                        "data": {
                            "confirm_id": confirm_id,
                            "approved": approved,
                        }
                    });
                    let _ = ws.send(Message::Text(msg.to_string().into()));
                }
                UiToBrain::UserStop { scope } => {
                    active_task = false;
                    let msg = json!({
                        "type": "computer.input.nack",
                        "id": make_id(),
                        "session": session_id,
                        "ts": ts_now(),
                        "data": {
                            "scope": scope,
                            "cmd_ids": [],
                            "released": [],
                        }
                    });
                    let _ = ws.send(Message::Text(msg.to_string().into()));
                }
                UiToBrain::SetLive { on, provider, speak } => {
                    live_on = on;
                    speak_live = speak;
                    if on {
                        if verified {
                            send_frame(&mut ws, &mut frame_seq, &mut last_scale, &session_id, &mut make_id);
                            send_client_state(&mut ws, &session_id, ts_now(), &mut make_id, cfg.drive_consent);
                            last_frame_at = Instant::now();
                            let msg = json!({
                                "type": "live.start",
                                "id": make_id(),
                                "session": session_id,
                                "ts": ts_now(),
                                "data": {
                                    "provider": provider,
                                    "speak": speak,
                                }
                            });
                            let _ = ws.send(Message::Text(msg.to_string().into()));
                        }
                    } else {
                        if let Some(rec) = mic.take() {
                            rec.stop();
                        }
                        let msg = json!({
                            "type": "live.stop",
                            "id": make_id(),
                            "session": session_id,
                            "ts": ts_now(),
                            "data": {}
                        });
                        let _ = ws.send(Message::Text(msg.to_string().into()));
                    }
                }
                UiToBrain::SetMemory(text) => {
                    if verified {
                        let msg = json!({
                            "type": "memory.set",
                            "id": make_id(),
                            "session": session_id,
                            "ts": ts_now(),
                            "data": { "text": text }
                        });
                        let _ = ws.send(Message::Text(msg.to_string().into()));
                    }
                }
                UiToBrain::InsertAnswer(text) => {
                    if verified {
                        let msg = json!({
                            "type": "answer.insert",
                            "id": make_id(),
                            "session": session_id,
                            "ts": ts_now(),
                            "data": { "text": text }
                        });
                        let _ = ws.send(Message::Text(msg.to_string().into()));
                    }
                }
                UiToBrain::DrawEvent { kind, ids, by } => {
                    if verified {
                        let msg = json!({
                            "type": "draw.event",
                            "id": make_id(),
                            "session": session_id,
                            "ts": ts_now(),
                            "data": {
                                "kind": kind,
                                "ids": ids,
                                "by": by,
                            }
                        });
                        let _ = ws.send(Message::Text(msg.to_string().into()));
                    }
                }
                UiToBrain::UpdateSettings {
                    confirm_countdown: cd,
                    speak_live: sp,
                } => {
                    confirm_countdown = cd;
                    speak_live = sp;
                }
            }
        }

        if !alive.load(Ordering::SeqCst) {
            break;
        }

        // 2. Drain microphone PCM chunks & send binary audio frames (or buffer until session.created)
        if let Some(rec) = &mic {
            while let Ok((pcm, level)) = rec.pcm_rx.try_recv() {
                let _ = ev_tx.send(BrainEvent::MicLevel(level));
                if verified {
                    audio_seq += 1;
                    let bin = encode_media(MEDIA_AUDIO_IN, ts_now(), audio_seq, &pcm);
                    let _ = ws.send(Message::Binary(bin.into()));
                } else if pending_audio.len() < 500 {
                    pending_audio.push(pcm);
                }
            }
        }

        // 3. Periodic screen frame streaming while active or live
        if verified {
            let interval = if active_task || live_on {
                Duration::from_millis(850)
            } else {
                Duration::from_secs(4)
            };
            if last_frame_at.elapsed() >= interval {
                send_frame(&mut ws, &mut frame_seq, &mut last_scale, &session_id, &mut make_id);
                last_frame_at = Instant::now();
            }
        }

        // 4. Read incoming WebSocket frames
        match ws.read() {
            Ok(Message::Text(txt)) => {
                if let Ok(env) = serde_json::from_str::<Value>(&txt) {
                    let kind = env.get("type").and_then(Value::as_str).unwrap_or("");
                    let d = env.get("data").cloned().unwrap_or(Value::Null);
                    match kind {
                        "session.created" => {
                            if let Some(expected) = &expected_brain_proof {
                                let got = d.get("owner_proof").and_then(Value::as_str).unwrap_or("");
                                if got != expected.as_str() {
                                    let _ = ev_tx.send(BrainEvent::Disconnected(
                                        "Brain failed owner verification; closing session.".to_string(),
                                    ));
                                    break;
                                }
                            }
                            verified = true;
                            let sid = d
                                .get("session")
                                .and_then(Value::as_str)
                                .unwrap_or("s1")
                                .to_string();
                            session_id = Some(sid.clone());
                            let _ = ev_tx.send(BrainEvent::Connected {
                                session_id: sid,
                                provider: d.get("provider").and_then(Value::as_str).map(str::to_string),
                                decider: d.get("decider").and_then(Value::as_str).map(str::to_string),
                                stt: d.get("stt").and_then(Value::as_str).map(str::to_string),
                                voice_local: d.get("voice_local").and_then(Value::as_bool),
                                screen_local: d.get("screen_local").and_then(Value::as_bool),
                            });
                            // Send initial memory context & initial screen frame
                            if !cfg.memory_context.is_empty() {
                                let msg = json!({
                                    "type": "memory.set",
                                    "id": make_id(),
                                    "session": session_id,
                                    "ts": ts_now(),
                                    "data": { "text": cfg.memory_context }
                                });
                                let _ = ws.send(Message::Text(msg.to_string().into()));
                            }
                            send_frame(&mut ws, &mut frame_seq, &mut last_scale, &session_id, &mut make_id);
                            send_client_state(&mut ws, &session_id, ts_now(), &mut make_id, cfg.drive_consent);
                            last_frame_at = Instant::now();
                            // Flush any audio buffered while the brain was still connecting
                            for pcm in pending_audio.drain(..) {
                                audio_seq += 1;
                                let bin = encode_media(MEDIA_AUDIO_IN, ts_now(), audio_seq, &pcm);
                                let _ = ws.send(Message::Binary(bin.into()));
                            }
                            if pending_audio_end && !live_on {
                                pending_audio_end = false;
                                let msg = json!({
                                    "type": "input.audio.end",
                                    "id": make_id(),
                                    "session": session_id,
                                    "ts": ts_now(),
                                    "data": {}
                                });
                                let _ = ws.send(Message::Text(msg.to_string().into()));
                            }
                        }
                        "computer.label.updated" => {
                            let label = d
                                .get("label")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            let detail = d.get("detail").and_then(Value::as_str).map(str::to_string);
                            if label == "Done" || label == "Idle" || label.is_empty() {
                                active_task = false;
                            }
                            let _ = ev_tx.send(BrainEvent::LabelUpdated { label, detail });
                        }
                        "say" => {
                            if let Some(text) = d.get("text").and_then(Value::as_str) {
                                let _ = ev_tx.send(BrainEvent::Say(text.to_string()));
                            }
                        }
                        "error" => {
                            let code = d.get("code").and_then(Value::as_str).unwrap_or("error").to_string();
                            let message = d
                                .get("message")
                                .and_then(Value::as_str)
                                .unwrap_or("Unknown error")
                                .to_string();
                            let _ = ev_tx.send(BrainEvent::Error { code, message });
                        }
                        "task.updated" => {
                            let task_id = d
                                .get("task_id")
                                .map(|v| match v {
                                    Value::String(s) => s.clone(),
                                    Value::Number(n) => n.to_string(),
                                    _ => String::new(),
                                })
                                .unwrap_or_default();
                            let title = d.get("title").and_then(Value::as_str).unwrap_or("").to_string();
                            let state = d.get("state").and_then(Value::as_str).unwrap_or("").to_string();
                            let notes = d.get("notes").and_then(Value::as_array).map(|arr| {
                                arr.iter()
                                    .filter_map(|v| v.as_str().map(str::to_string))
                                    .collect()
                            });
                            active_task = state == "active";
                            let _ = ev_tx.send(BrainEvent::TaskUpdated {
                                task_id,
                                title,
                                state,
                                notes,
                            });
                        }
                        "clock.report" => {
                            if let Some(cmd_id) = d.get("cmd_id").and_then(Value::as_str) {
                                let _ = ev_tx.send(BrainEvent::ClockReport {
                                    cmd_id: cmd_id.to_string(),
                                    obs: d.get("obs").and_then(Value::as_f64),
                                    net: d.get("net").and_then(Value::as_f64),
                                    inf: d.get("inf").and_then(Value::as_f64),
                                    disp: d.get("disp").and_then(Value::as_f64),
                                    app: d.get("app").and_then(Value::as_f64),
                                    fb: d.get("fb").and_then(Value::as_f64),
                                });
                            }
                        }
                        "computer.safety.finished" => {
                            let cmd_id = d
                                .get("cmd_id")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            let outcome = d
                                .get("outcome")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            let reason = d
                                .get("reason")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            if !outcome.is_empty() && !reason.is_empty() {
                                let _ = ev_tx.send(BrainEvent::SafetyVerdict {
                                    cmd_id,
                                    outcome,
                                    reason,
                                });
                            }
                        }
                        "confirm.request" => {
                            let confirm_id = d
                                .get("confirm_id")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            let summary = d
                                .get("summary")
                                .and_then(Value::as_str)
                                .or_else(|| d.get("line").and_then(Value::as_str))
                                .unwrap_or("Confirm action")
                                .to_string();
                            let server_cd = d
                                .get("countdown_s")
                                .or_else(|| d.get("countdown"))
                                .and_then(Value::as_f64)
                                .unwrap_or(confirm_countdown);
                            let cd = server_cd.min(confirm_countdown).max(1.0) as f32;
                            let _ = ev_tx.send(BrainEvent::ConfirmRequest {
                                confirm_id,
                                summary,
                                countdown: cd,
                            });
                        }
                        "ink.draw" => {
                            let shape = d.get("shape").and_then(Value::as_str).unwrap_or("rect").to_string();
                            let p = d.get("params").filter(|v| v.is_object()).unwrap_or(&d);
                            let (sx, sy) = last_scale;
                            let x = p.get("x").and_then(Value::as_f64).unwrap_or(0.0) as f32 * sx;
                            let y = p.get("y").and_then(Value::as_f64).unwrap_or(0.0) as f32 * sy;
                            let w = p.get("w").and_then(Value::as_f64).unwrap_or(40.0) as f32 * sx;
                            let h = p.get("h").and_then(Value::as_f64).unwrap_or(40.0) as f32 * sy;
                            let end_x = p.get("end_x").and_then(Value::as_f64).map(|v| v as f32 * sx);
                            let end_y = p.get("end_y").and_then(Value::as_f64).map(|v| v as f32 * sy);
                            let text = p.get("text").and_then(Value::as_str).map(str::to_string);
                            let color = d.get("color").and_then(Value::as_str).map(str::to_string);
                            let _ = ev_tx.send(BrainEvent::InkDraw {
                                shape,
                                x,
                                y,
                                w,
                                h,
                                end_x,
                                end_y,
                                text,
                                color,
                            });
                        }
                        "ax.query" => {
                            if let Some(qid) = d.get("query_id").and_then(Value::as_str) {
                                let reply = json!({
                                    "type": "ax.result",
                                    "id": make_id(),
                                    "session": session_id,
                                    "ts": ts_now(),
                                    "data": { "query_id": qid, "elements": [] }
                                });
                                let _ = ws.send(Message::Text(reply.to_string().into()));
                            }
                        }
                        "live.state" => {
                            let on = d.get("on").and_then(Value::as_bool).unwrap_or(false);
                            live_on = on;
                            let _ = ev_tx.send(BrainEvent::LiveState {
                                on,
                                provider: d.get("provider").and_then(Value::as_str).map(str::to_string),
                                fps: d.get("fps").and_then(Value::as_f64),
                                error: d.get("error").and_then(Value::as_str).map(str::to_string),
                            });
                        }
                        "live.transcript" => {
                            let role = d.get("role").and_then(Value::as_str).unwrap_or("user").to_string();
                            let text = d.get("text").and_then(Value::as_str).unwrap_or("").to_string();
                            let is_final = d.get("final").and_then(Value::as_bool).unwrap_or(false);
                            let _ = ev_tx.send(BrainEvent::LiveTranscript { role, text, is_final });
                        }
                        "computer.commands" => {
                            let mut results = Vec::new();
                            if let Some(cmds) = d
                                .get("cmds")
                                .or_else(|| d.get("commands"))
                                .and_then(Value::as_array)
                            {
                                for c in cmds {
                                    let cmd_id = c
                                        .get("cmd_id")
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .to_string();
                                    let line = c
                                        .get("line")
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .trim()
                                        .to_string();
                                    let mode_str = c
                                        .get("mode")
                                        .and_then(Value::as_str)
                                        .unwrap_or(cfg.mode.as_str());
                                    let is_dry = mode_str == "dry-run" || cfg.mode == InputMode::DryRun;
                                    let is_guide = mode_str == "guide" || cfg.mode == InputMode::Guide;
                                    let is_drive = mode_str == "drive" && cfg.mode == InputMode::Drive;

                                    let (ok, via, err_msg) = handle_wire_command(
                                        &line,
                                        is_dry,
                                        is_guide,
                                        is_drive,
                                        cfg.drive_consent,
                                        last_scale,
                                        cfg.screen_w as i32,
                                        cfg.screen_h as i32,
                                        &ev_tx,
                                    );
                                    let _ = ev_tx.send(BrainEvent::CommandExecuted {
                                        cmd_id: cmd_id.clone(),
                                        line: line.clone(),
                                        ok,
                                        via: via.to_string(),
                                        error: err_msg.clone(),
                                        waited_ms: None,
                                    });
                                    let mut r = json!({
                                        "cmd_id": cmd_id,
                                        "ok": ok,
                                        "at": ts_now(),
                                        "observed": { "via": via },
                                    });
                                    if let Some(em) = err_msg {
                                        r["error"] = json!(em);
                                    }
                                    results.push(r);
                                }
                            }
                            if !results.is_empty() {
                                let ack = json!({
                                    "type": "computer.command.results",
                                    "id": make_id(),
                                    "session": session_id,
                                    "ts": ts_now(),
                                    "data": { "results": results }
                                });
                                let _ = ws.send(Message::Text(ack.to_string().into()));
                                // Capture fresh post-action frame & client state immediately
                                send_frame(&mut ws, &mut frame_seq, &mut last_scale, &session_id, &mut make_id);
                                send_client_state(&mut ws, &session_id, ts_now(), &mut make_id, cfg.drive_consent);
                                last_frame_at = Instant::now();
                            }
                        }
                        _ => {}
                    }
                }
            }
            Ok(Message::Binary(bin)) => {
                if bin.len() > 13 && bin[0] == MEDIA_VOICE_OUT && speak_live {
                    play_pcm_chunk(&mut voice_player, &bin[13..]);
                }
            }
            Ok(Message::Close(frame)) => {
                let why = frame
                    .map(|f| f.reason.to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "Brain closed the connection.".to_string());
                let _ = ev_tx.send(BrainEvent::Disconnected(why));
                break;
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(ref e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(err) => {
                let _ = ev_tx.send(BrainEvent::Disconnected(format!(
                    "Brain connection closed: {err}"
                )));
                break;
            }
        }
    }

    if let Some(rec) = mic {
        rec.stop();
    }
    if let Some(mut vp) = voice_player {
        let _ = vp.kill();
        let _ = vp.wait();
    }
    let _ = ws.close(None);
    cleanup_child(child_brain);
    cleanup_child(child_proxy);
}

fn cleanup_child(child: Option<Child>) {
    if let Some(mut c) = child {
        let _ = c.kill();
        let _ = c.wait();
    }
}

fn play_pcm_chunk(player: &mut Option<Child>, pcm: &[u8]) {
    if player.is_none() {
        let child = Command::new("pw-play")
            .args(["--raw", "--format", "s16", "--rate", "24000", "--channels", "1", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok();
        *player = child;
    }
    if let Some(ch) = player.as_mut()
        && let Some(stdin) = ch.stdin.as_mut()
    {
        let _ = stdin.write_all(pcm);
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_wire_command(
    line: &str,
    is_dry: bool,
    is_guide: bool,
    is_drive: bool,
    drive_consent: bool,
    scale: (f32, f32),
    screen_w: i32,
    screen_h: i32,
    ev_tx: &Sender<BrainEvent>,
) -> (bool, &'static str, Option<String>) {
    let trimmed = line.trim();
    if trimmed == "clear" {
        let _ = ev_tx.send(BrainEvent::ClearDrawings);
        return (true, "overlay", None);
    }

    // Check `x-draw` overlay command first
    if let Ok(parsed) = freefall_gpui_draw::parse_line(trimmed) {
        if let freefall_gpui_draw::DrawCommand::Answer { markdown, .. } = &parsed.command {
            let _ = ev_tx.send(BrainEvent::Say(markdown.clone()));
        }
        let _ = ev_tx.send(BrainEvent::DrawLine {
            line: trimmed.to_string(),
            scale_x: scale.0,
            scale_y: scale.1,
        });
        return (true, "overlay", None);
    }

    if let Some(rest) = trimmed.strip_prefix("wait ") {
        let ms: u64 = rest.trim().parse().unwrap_or(200).min(5000);
        std::thread::sleep(Duration::from_millis(ms));
        return (true, "wait", None);
    }

    if let Some(rest) = trimmed.strip_prefix("say ") {
        let msg = rest.trim().trim_matches('"').to_string();
        if !msg.is_empty() {
            let _ = ev_tx.send(BrainEvent::Say(msg));
        }
        return (true, "say", None);
    }

    if trimmed.starts_with("done") {
        return (true, "done", None);
    }

    if let Some(rest) = trimmed.strip_prefix("point ") {
        let parts: Vec<&str> = rest.split_whitespace().collect();
        if parts.len() >= 2
            && let (Ok(x), Ok(y)) = (parts[0].parse::<f32>(), parts[1].parse::<f32>())
        {
            let _ = ev_tx.send(BrainEvent::FlyTo {
                x: x * scale.0,
                y: y * scale.1,
                ripple: false,
                hold_secs: Some(6.0),
            });
            return (true, "overlay", None);
        }
    }

    if let Some(mut act) = parse_action_line(trimmed) {
        if let Some((fx, fy, ripple)) = act.scale_coords(scale.0, scale.1) {
            let _ = ev_tx.send(BrainEvent::FlyTo {
                x: fx,
                y: fy,
                ripple,
                hold_secs: None,
            });
        }

        return dispatch_drive_action(&act, is_dry, is_guide, is_drive, drive_consent, |a| {
            execute_actions(&[a.clone()], screen_w, screen_h).map(|_| ())
        });
    }

    (true, "noop", None)
}

fn dispatch_drive_action(
    act: &ActionCmd,
    is_dry: bool,
    is_guide: bool,
    is_drive: bool,
    drive_consent: bool,
    exec: impl FnOnce(&ActionCmd) -> Result<(), String>,
) -> (bool, &'static str, Option<String>) {
    if is_dry {
        return (true, "dry-run", None);
    }
    if is_guide {
        return (
            false,
            "guide",
            Some("Guide mode never posts input.".to_string()),
        );
    }
    if !is_drive {
        // Background mode on Wayland never hijacks the user's real pointer.
        return (true, "background", None);
    }
    if !drive_consent {
        return (
            false,
            "drive",
            Some("Drive mode requires explicit consent.".to_string()),
        );
    }
    match exec(act) {
        Ok(()) => (true, "uinput", None),
        Err(err) => (false, "uinput", Some(err)),
    }
}

// =============================================================================
// Local TTS, Speech-Model CLI, App Notes & Agent CLI Detection
// =============================================================================

pub fn speak_local_reply(text: &str, rate_0_to_1: f32) {
    let text = text.trim().to_string();
    if text.is_empty() {
        return;
    }
    let wpm = (120.0 + rate_0_to_1.clamp(0.0, 1.0) * 120.0).round() as u32;
    std::thread::spawn(move || {
        let _ = Command::new("espeak-ng")
            .args(["-s", &wpm.to_string(), "--", &text])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
}

#[derive(Clone, Debug)]
pub enum SpeechCliEvent {
    Status(String, SpeechModelState),
    Progress(String, f32),
    Installed(String),
    Removed(String),
    Error(String, String),
}

pub fn spawn_speech_model_status(tx: Sender<SpeechCliEvent>) {
    std::thread::spawn(move || {
        let py = find_python_bin();
        let Ok(out) = Command::new(&py)
            .args(["-m", "freefall.cli", "speech-model", "status"])
            .output()
        else {
            return;
        };
        let stdout = String::from_utf8_lossy(&out.stdout);
        for line in stdout.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() == 2 {
                let state = match parts[1] {
                    "ready" => SpeechModelState::Ready,
                    "missing" => SpeechModelState::Missing,
                    "unavailable" => SpeechModelState::Unavailable,
                    _ => continue,
                };
                let _ = tx.send(SpeechCliEvent::Status(parts[0].to_string(), state));
            }
        }
    });
}

pub fn spawn_speech_model_install(id: String, tx: Sender<SpeechCliEvent>) {
    std::thread::spawn(move || {
        let py = find_python_bin();
        let Ok(mut child) = Command::new(&py)
            .args(["-u", "-m", "freefall.cli", "speech-model", "install", &id])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        else {
            let _ = tx.send(SpeechCliEvent::Error(
                id,
                "Could not launch speech-model installer.".to_string(),
            ));
            return;
        };
        if let Some(stdout) = child.stdout.take() {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some(rest) = line.strip_prefix("progress ")
                    && let Ok(p) = rest.trim().parse::<f32>()
                {
                    let _ = tx.send(SpeechCliEvent::Progress(id.clone(), p.clamp(0.0, 1.0)));
                } else if let Some(rest) = line.strip_prefix("error ") {
                    let _ = tx.send(SpeechCliEvent::Error(id.clone(), rest.trim().to_string()));
                }
            }
        }
        if let Ok(status) = child.wait() {
            if status.success() {
                let _ = tx.send(SpeechCliEvent::Installed(id));
            } else {
                let _ = tx.send(SpeechCliEvent::Error(
                    id,
                    "The speech model could not be installed.".to_string(),
                ));
            }
        }
    });
}

pub fn spawn_speech_model_remove(id: String, tx: Sender<SpeechCliEvent>) {
    std::thread::spawn(move || {
        let py = find_python_bin();
        let ok = Command::new(&py)
            .args(["-m", "freefall.cli", "speech-model", "remove", &id])
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            let _ = tx.send(SpeechCliEvent::Removed(id));
        } else {
            let _ = tx.send(SpeechCliEvent::Error(
                id,
                "The speech model could not be removed.".to_string(),
            ));
        }
    });
}

/// Detect installed signed-in agent CLIs (`codex`, `claude`, `agy`) without reading credential files.
pub fn detect_agent_accounts(tx: Sender<HashMap<String, String>>) {
    std::thread::spawn(move || {
        let mut found = HashMap::new();
        for (name, bin, args) in [
            ("codex", "codex", &["login", "status"][..]),
            ("claude", "claude", &["auth", "status"][..]),
            ("agy", "agy", &["login", "--status"][..]),
        ] {
            let status = match Command::new(bin).args(args).output() {
                Err(_) => "missing",
                Ok(out) => {
                    let text = format!(
                        "{} {}",
                        String::from_utf8_lossy(&out.stdout),
                        String::from_utf8_lossy(&out.stderr)
                    )
                    .to_ascii_lowercase();
                    if out.status.success()
                        && (text.contains("logged in")
                            || text.contains("signed in")
                            || text.contains("authenticated"))
                    {
                        "signed_in"
                    } else {
                        "signed_out"
                    }
                }
            };
            found.insert(name.to_string(), status.to_string());
        }
        let _ = tx.send(found);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input_linux::MouseButton;

    fn sample_cfg(mode: InputMode, drive_consent: bool) -> SessionLaunchConfig {
        SessionLaunchConfig {
            brain_url: "ws://127.0.0.1:8765/v1/session".into(),
            auto_start_brain: true,
            provider_name: "OpenCode".into(),
            provider_spec: "openai-compatible:claude-haiku-5-5".into(),
            custom_base_url: OPENCODE_BASE_URL.into(),
            keys: HashMap::new(),
            mode,
            drive_consent,
            capture_mode: CaptureMode::Screen,
            target_app: None,
            confirmations: true,
            confirm_countdown: 3.0,
            drawings_visible: true,
            voice_local: true,
            voice_language: "pt".into(),
            speech_model: "parakeet:v3".into(),
            speak_live: false,
            blank_frames: false,
            memory_context: String::new(),
            screen_w: 1920,
            screen_h: 1080,
        }
    }

    #[test]
    fn session_create_payload_enables_drive_mode_with_consent() {
        let cfg = sample_cfg(InputMode::Drive, true);
        let data = build_session_create_data(&cfg, Some("nonce1"), Some("proof1"));
        assert_eq!(data["mode"], "drive");
        assert_eq!(data["drive_consent"], true);
        assert_eq!(data["modes"], json!(["dry-run", "drive"]));
        assert_eq!(data["owner_nonce"], "nonce1");
        assert_eq!(data["owner_proof"], "proof1");
    }

    #[test]
    fn drive_action_dispatch_executes_only_in_drive_with_consent() {
        let act = ActionCmd::Click {
            x: 960,
            y: 540,
            button: MouseButton::Left,
            count: 1,
        };

        // Dry-run never invokes OS executor
        let mut called = false;
        let res = dispatch_drive_action(&act, true, false, false, true, |_| {
            called = true;
            Ok(())
        });
        assert_eq!(res, (true, "dry-run", None));
        assert!(!called);

        // Guide refuses mutating input
        let res = dispatch_drive_action(&act, false, true, false, true, |_| {
            called = true;
            Ok(())
        });
        assert!(!res.0);
        assert_eq!(res.1, "guide");
        assert!(!called);

        // Background mode does not move the real pointer even when drive_consent is true
        let res = dispatch_drive_action(&act, false, false, false, true, |_| {
            called = true;
            Ok(())
        });
        assert_eq!(res, (true, "background", None));
        assert!(!called);

        // Drive without consent refuses cleanly
        let res = dispatch_drive_action(&act, false, false, true, false, |_| {
            called = true;
            Ok(())
        });
        assert!(!res.0);
        assert_eq!(res.1, "drive");
        assert!(!called);

        // Drive with consent invokes OS executor via uinput
        let res = dispatch_drive_action(&act, false, false, true, true, |_| {
            called = true;
            Ok(())
        });
        assert_eq!(res, (true, "uinput", None));
        assert!(called);
    }

    #[test]
    fn drive_type_command_dispatches_and_propagates_errors() {
        let act = parse_action_line("type \"https://mail.google.com\\n\"").unwrap();
        let mut typed = String::new();
        let ok = dispatch_drive_action(&act, false, false, true, true, |a| {
            if let ActionCmd::Type { text } = a {
                typed = text.clone();
            }
            Ok(())
        });
        assert_eq!(ok, (true, "uinput", None));
        assert_eq!(typed, "https://mail.google.com\n");

        let failed = dispatch_drive_action(&act, false, false, true, true, |_| {
            Err("wtype (type) failed: compositor rejected".to_string())
        });
        assert_eq!(
            failed,
            (
                false,
                "uinput",
                Some("wtype (type) failed: compositor rejected".to_string())
            )
        );
    }
}
