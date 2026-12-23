//! Drawing (`x-draw`) through a whole session against a scripted brain, with
//! the fake drawing layer. Nothing on this machine is drawn or captured.

use std::time::Duration;

use freefall_client_core::draw::{SECURE_FIELD, Shape};
use freefall_client_core::fakes::{self, FakeDraw, FakeHandles};
use freefall_client_core::privacy::{AxNode, CaptureScope, TargetBinding};
use freefall_client_core::protocol::*;
use freefall_client_core::safety::{Decision, UserEvent, UserEventKind};
use freefall_client_core::transport::{Incoming, MemTransport, Transport, mem_pair};
use freefall_client_core::{Client, ClientConfig};
use serde_json::{Value, json};

const APP: TargetBinding = TargetBinding {
    pid: 4242,
    start_time: 1,
};
const T: Duration = Duration::from_millis(200);

struct Brain(MemTransport);

impl Brain {
    fn say(&mut self, kind: &str, data: Value) {
        let env = json!({"type": kind, "id": "evt_b", "session": "s_1", "ts": 1.0, "data": data});
        self.0.send_text(env.to_string()).unwrap();
    }
    /// The next text event (binary frames are skipped).
    fn expect(&mut self, kind: &str) -> Value {
        loop {
            match self.0.recv(T).unwrap().expect("client sent nothing") {
                Incoming::Text(t) => {
                    let v: Value = serde_json::from_str(&t).unwrap();
                    assert_eq!(v["type"], json!(kind), "{v}");
                    return v["data"].clone();
                }
                Incoming::Binary(_) => continue,
                Incoming::Closed => panic!("closed"),
            }
        }
    }
}

struct S {
    c: Client<MemTransport>,
    brain: Brain,
    h: FakeHandles,
    draw: Option<FakeDraw>,
    create: Value,
}

fn session(mode: Mode, private: bool, draws: bool) -> S {
    let (client_end, brain_end) = mem_pair();
    let (mut backends, h) = fakes::backends(private.then_some(APP));
    let draw = draws.then(FakeDraw::default);
    if let Some(d) = &draw {
        backends.draw = Some(Box::new(d.clone()));
    }
    let mut cfg = ClientConfig::new("freefall-windows/0.3");
    cfg.mode = mode;
    if private {
        cfg.scope = CaptureScope::Private {
            display: 1,
            binding: APP,
            name: "FixtureApp".into(),
        };
    }
    let mut brain = Brain(brain_end);
    brain.say("session.created", json!({"session": "s_1", "brain": "freefall/0.2"}));
    let mut c = Client::new(cfg, client_end, backends);
    c.start(Duration::from_secs(1)).unwrap();
    let create = brain.expect("session.create");
    assert!(c.capture_once().unwrap());
    brain.expect("media.frame.meta");
    if private {
        brain.expect("ax.elements");
    }
    S {
        c,
        brain,
        h,
        draw,
        create,
    }
}

impl S {
    fn run(&mut self, cmds: Value) -> Vec<Value> {
        self.brain.say("computer.commands", json!({ "cmds": cmds }));
        self.c.pump(T).unwrap();
        self.brain.expect("computer.command.results")["results"]
            .as_array()
            .unwrap()
            .clone()
    }
    fn line(&mut self, line: &str) -> Value {
        let mode = self.create["mode"].clone();
        self.run(json!([{"cmd_id": "d1", "line": line, "frame_seq": 1, "mode": mode}]))[0].clone()
    }
    fn shown(&self) -> Vec<Shape> {
        let d = self.draw.as_ref().unwrap();
        d.shown
            .borrow()
            .last()
            .map(|s| s.drawings.iter().map(|d| d.shape).collect())
            .unwrap_or_default()
    }
}

fn esc(t: f64) -> UserEvent {
    UserEvent {
        kind: UserEventKind::KeyDown { escape: true },
        tag: 0,
        t,
    }
}

#[test]
fn draw_is_advertised_only_with_a_drawing_layer() {
    let with = session(Mode::Guide, false, true);
    let caps = with.create["capabilities"].as_array().unwrap();
    assert!(caps.contains(&json!("draw")));
    assert!(!caps.contains(&json!("draw.visible")), "the layer is never in a frame");
    let without = session(Mode::Guide, false, false);
    assert!(
        !without.create["capabilities"]
            .as_array()
            .unwrap()
            .contains(&json!("draw"))
    );
}

#[test]
fn guide_draws_every_shape_and_posts_nothing() {
    let mut s = session(Mode::Guide, false, true);
    let lines = [
        r#"point 640 360 "Here""#,
        r#"box 100 100 200 80 "Save" @save"#,
        "circle 400 400 50",
        "ellipse 10 10 80 40",
        r#"arrow 50 50 300 300 "this way""#,
        "line 10 700 300 700",
        "stroke 10 10 40 40 80 20",
        r#"step 1 900 100 "First""#,
        r#"label 900 300 "Settings""#,
        r#"card 600 500 "Two\nlines""#,
        r#"text 20 780 "plain""#,
        "pen 700 700 10 0 0 10",
        "marker 700 600 40 0",
        r##"answer "# Answer\n- the menu""##,
    ];
    for line in lines {
        let r = s.line(line);
        assert_eq!(r["ok"], json!(true), "{line}: {r}");
        assert_eq!(r["observed"]["via"], json!("overlay"), "{line}");
    }
    assert_eq!(s.shown().len(), lines.len());
    assert!(s.h.posted.borrow().is_empty(), "drawings never post input");
    // Guide still refuses acting lines.
    assert_eq!(
        s.line("click 10 10")["error"],
        json!("bad_command: guide mode never acts")
    );
    // A later line with the same id replaces it; erase and clear remove.
    s.line(r#"box 120 100 200 80 "Save" @save"#);
    assert_eq!(s.shown().len(), lines.len());
    s.line("erase @save");
    assert_eq!(s.shown().len(), lines.len() - 1);
    s.line("erase 380 380 40 40");
    assert!(!s.shown().contains(&Shape::Circle));
    s.line("clear");
    assert!(s.shown().is_empty());
}

#[test]
fn bad_draw_lines_and_limits_are_refused_and_the_run_goes_on() {
    let mut s = session(Mode::DryRun, false, true);
    assert!(
        s.line("box 1 2 3")["error"]
            .as_str()
            .unwrap()
            .starts_with("bad_command")
    );
    assert!(
        s.line("box 1270 0 50 10")["error"]
            .as_str()
            .unwrap()
            .contains("outside the frame")
    );
    for i in 0..8 {
        assert_eq!(s.line(&format!("box {} 10 5 5 keep", i * 10))["ok"], json!(true));
    }
    assert!(
        s.line("box 1 600 5 5 keep")["error"]
            .as_str()
            .unwrap()
            .starts_with("draw_limit")
    );
    assert_eq!(s.line("box 1 600 5 5")["ok"], json!(true), "not kept: still fits");
}

#[test]
fn one_esc_clears_the_drawings_and_says_so_twice_stops() {
    let mut s = session(Mode::Guide, false, true);
    s.line("circle 400 400 50");
    assert_eq!(s.c.on_user_event(esc(1.0)).unwrap(), Decision::Ignore);
    let e = s.brain.expect("draw.event");
    assert_eq!(e, json!({"kind": "cleared", "by": "user"}));
    assert!(s.shown().is_empty());
    assert_eq!(s.c.on_user_event(esc(1.3)).unwrap(), Decision::KillAll);
    assert!(s.c.stopped());
    // Nothing drawn: one Esc sends no draw.event.
    let mut quiet = session(Mode::Guide, false, true);
    quiet.c.on_user_event(esc(1.0)).unwrap();
    quiet.line("clear");
}

#[test]
fn never_drawn_over_a_password_field_full_screen() {
    let mut s = session(Mode::Guide, false, true);
    let d = s.draw.clone().unwrap();
    // A password field at global 500,300 (the fake frame is the display, 1:1).
    d.fields.borrow_mut().push([500.0, 300.0, 200.0, 30.0]);
    let r = s.line("box 480 290 100 40");
    assert_eq!(r["error"], json!(SECURE_FIELD));
    assert!(s.shown().is_empty());
    assert_eq!(s.line("box 10 10 100 40")["ok"], json!(true), "elsewhere is fine");
    // A label whose text would run over the field.
    assert_eq!(
        s.line(r#"label 420 315 "a label that runs well over the field""#)["error"],
        json!(SECURE_FIELD)
    );
    // The lookup failed: refused (fail closed).
    *d.fields_fail.borrow_mut() = Some("uia timeout".into());
    assert_eq!(s.line("box 10 600 10 10")["error"], json!(SECURE_FIELD));
}

#[test]
fn private_mode_checks_the_targets_own_password_fields_and_rows() {
    let mut s = session(Mode::Guide, true, true);
    s.h.tree.borrow_mut().push(AxNode {
        role: "group".into(),
        owner: Some(APP),
        rect: [0, 0, 1280, 800],
        enabled: true,
        children: vec![
            AxNode {
                role: "field".into(),
                secure: true,
                enabled: true,
                owner: Some(APP),
                rect: [300, 300, 200, 30],
                ..Default::default()
            },
            AxNode {
                role: "button".into(),
                title: Some("Sign in".into()),
                enabled: true,
                owner: Some(APP),
                rect: [300, 600, 100, 30],
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    assert!(s.c.capture_once().unwrap());
    s.brain.expect("media.frame.meta");
    let table = s.brain.expect("ax.elements");
    let name = table["table"].clone();
    let n_of = |role: &str| {
        table["elements"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["role"] == json!(role))
            .unwrap()["n"]
            .clone()
    };
    let (pw, button) = (n_of("password"), n_of("button"));
    let el = |line: &str, n: &Value| json!([{"cmd_id": "e", "line": line, "frame_seq": 2, "mode": "guide", "element": {"table": name, "n": n}}]);
    let r = s.run(el(&format!("box #{pw}"), &pw));
    assert_eq!(r[0]["error"], json!(SECURE_FIELD), "a password row is never drawn on");
    let r = s.run(el(&format!("box #{button} \"Sign in\""), &button));
    assert_eq!(r[0]["ok"], json!(true), "{}", r[0]);
    assert_eq!(s.line("box 310 290 40 20")["error"], json!(SECURE_FIELD));
    assert!(
        s.draw.as_ref().unwrap().asked.borrow().is_empty(),
        "Private mode reads only the target, never the windows under the drawing"
    );
}

#[test]
fn a_client_without_a_layer_acknowledges_draw_lines_as_no_input() {
    let mut s = session(Mode::Guide, false, false);
    for line in ["point 10 10", "circle 100 100 20", "highlight 1 1 5 5", "clear"] {
        let r = s.line(line);
        assert_eq!(r["observed"]["via"], json!("noop"), "{line}: {r}");
    }
}

#[test]
fn the_session_end_clears_the_layer() {
    let s = session(Mode::Guide, false, true);
    let d = s.draw.clone().unwrap();
    let mut s = s;
    s.line("circle 400 400 50");
    drop(s);
    assert!(d.shown.borrow().last().unwrap().drawings.is_empty());
}
