//! A request that is a task list ("1. ... 2. ...") becomes one task per line in
//! the brain. A command-line run has to stay until the last one ended: it used
//! to leave after the first, so the rest never ran and it still exited ok.
//! The real Python brain with the Demo model, the fake OS backends, any OS.
//!
//! Only the public entry points are used, so this file also compiles on a tree
//! without the fix. Runs when FREEFALL_PYTHON points at a Python with the brain
//! installed (`make test-clients` sets it); skipped otherwise.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use freefall_client_core::fakes;
use freefall_client_core::runner;

struct Brain(Child);

impl Drop for Brain {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The real brain with the scripted Demo model.
fn brain(name: &str) -> Option<(Brain, String)> {
    let Ok(python) = std::env::var("FREEFALL_PYTHON") else {
        eprintln!("skipped: set FREEFALL_PYTHON to a Python with the brain installed");
        return None;
    };
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let data = root.join(".scratch").join(format!("fake-brain-list-{name}"));
    std::fs::create_dir_all(&data).unwrap();
    let mut child = Command::new(python)
        .arg(root.join("clients").join("scripts").join("fake_brain.py"))
        .arg("--data-dir")
        .arg(&data)
        .current_dir(&root)
        // Its own home: the acting lock (~/.freefall) is per user, and
        // these brains run side by side.
        .env("HOME", &data)
        .env("USERPROFILE", &data)
        .env_remove("OPENAI_API_KEY")
        .env_remove("ANTHROPIC_API_KEY")
        .env_remove("GEMINI_API_KEY")
        .env_remove("OPENROUTER_API_KEY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("start the fake brain");
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let port = line
        .trim()
        .strip_prefix("PORT ")
        .unwrap_or_else(|| panic!("fake brain said {line:?}"))
        .to_string();
    Some((Brain(child), format!("ws://127.0.0.1:{port}/v1/session")))
}

/// How many answers a run of `text` printed, and every line it printed.
fn answers(url: &str, text: &str) -> (usize, Vec<String>) {
    let args = ["--brain", url, "--text", text, "--seconds", "20"].map(String::from);
    let a = runner::parse_args(&args).unwrap();
    let lines = runner::run("freefall-linux/0.3", &a, fakes::backends(None).0).unwrap();
    (lines.iter().filter(|l| l.starts_with("say:")).count(), lines)
}

#[test]
fn every_task_of_a_list_runs_before_the_run_ends() {
    let Some((_b, url)) = brain("all") else {
        return;
    };
    let (one, lines) = answers(&url, "show me a dry run");
    assert_eq!(one, 1, "{lines:?}");
    let (listed, lines) = answers(&url, "1. show me a dry run\n2. show me another dry run");
    assert_eq!(listed, 2, "the second task never ran: {lines:?}");
}
