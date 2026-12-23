//! Fake OS backends: a fixture frame, a scripted accessibility tree, an input
//! recorder. They run on any OS and never touch the real screen, pointer or
//! keyboard, so the whole client is testable on a Mac.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::backend::{Accessibility, AxAction, Backends, Capture, Frame, Input};
use crate::plan::{Held, PlannedEvent};
use crate::privacy::{AxNode, CapturePlan, ProcessProbe, TargetBinding, WindowInfo};
use crate::protocol::{AxElement, DisplayInfo, Mode};

/// 1280x800 JPEG: white, a blue button-sized block in the middle.
pub const FIXTURE_JPEG: &[u8] = include_bytes!("../fixtures/frame.jpg");
pub const FIXTURE_SIZE: [u32; 2] = [1280, 800];

pub struct FakeCapture {
    pub display: DisplayInfo,
    pub windows: Vec<WindowInfo>,
    /// The owner the next frames report (Private mode). None = full screen.
    pub owner: Option<TargetBinding>,
    pub grabs: Rc<RefCell<u32>>,
    /// Windows the fake reports as password managers (global points).
    pub password_managers: Rc<RefCell<Vec<[f64; 4]>>>,
    /// The target pid each password manager read was scoped to.
    pub password_manager_targets: Rc<RefCell<Vec<Option<u32>>>>,
    /// Every plan `grab` was given, in order.
    pub plans: Rc<RefCell<Vec<CapturePlan>>>,
    /// Password manager windows that open while the next grab runs.
    pub opens_during_grab: Rc<RefCell<Vec<[f64; 4]>>>,
    /// What each grab blacked out (`CapturePlan::hidden_after_grab`).
    pub hidden: Rc<RefCell<Vec<Vec<[f64; 4]>>>>,
}

impl FakeCapture {
    pub fn new() -> Self {
        FakeCapture {
            display: DisplayInfo {
                id: 1,
                width_pt: 1280.0,
                height_pt: 800.0,
                scale: 1.0,
                origin: [0.0, 0.0],
            },
            windows: Vec::new(),
            owner: None,
            grabs: Rc::new(RefCell::new(0)),
            password_managers: Rc::default(),
            password_manager_targets: Rc::default(),
            plans: Rc::default(),
            opens_during_grab: Rc::default(),
            hidden: Rc::default(),
        }
    }
}

impl Default for FakeCapture {
    fn default() -> Self {
        Self::new()
    }
}

impl Capture for FakeCapture {
    fn displays(&self) -> Vec<DisplayInfo> {
        vec![self.display.clone()]
    }
    fn display_bounds(&self, display: u32) -> Option<[f64; 4]> {
        (display == self.display.id).then_some([
            self.display.origin[0],
            self.display.origin[1],
            self.display.width_pt,
            self.display.height_pt,
        ])
    }
    fn windows(&self) -> Vec<WindowInfo> {
        self.windows.clone()
    }
    fn password_manager_windows(&self) -> Vec<[f64; 4]> {
        self.password_managers.borrow().clone()
    }
    fn password_manager_windows_for(&self, target_pid: Option<u32>) -> Vec<[f64; 4]> {
        self.password_manager_targets.borrow_mut().push(target_pid);
        self.password_manager_windows()
    }
    fn grab(&mut self, _display: u32, plan: &CapturePlan) -> Result<Frame, String> {
        *self.grabs.borrow_mut() += 1;
        self.plans.borrow_mut().push(plan.clone());
        let opened: Vec<[f64; 4]> = self.opens_during_grab.borrow_mut().drain(..).collect();
        self.password_managers.borrow_mut().extend(opened);
        let hidden = plan.hidden_after_grab(|| self.password_manager_windows_for(plan.target_pid));
        self.hidden.borrow_mut().push(hidden);
        // The fixture stands in for whatever the plan allows; Private-mode
        // frames report the owner the test set.
        let owner = if plan.keep.is_some() { self.owner } else { None };
        Ok(Frame {
            jpeg: FIXTURE_JPEG.to_vec(),
            width: FIXTURE_SIZE[0],
            height: FIXTURE_SIZE[1],
            owner,
        })
    }
}

#[derive(Default)]
pub struct FakeAccessibility {
    pub tree: Rc<RefCell<Vec<AxNode>>>,
    pub acted: Rc<RefCell<Vec<(String, AxAction)>>>,
    pub reads: Rc<RefCell<Vec<TargetBinding>>>,
    /// Every tree read fails with this error while it is set (a timeout, a
    /// dead AT-SPI bus).
    pub fail: Rc<RefCell<Option<String>>>,
}

impl Accessibility for FakeAccessibility {
    fn tree(&mut self, target: TargetBinding, _region: [f64; 4], _frame: [u32; 2]) -> Result<Vec<AxNode>, String> {
        self.reads.borrow_mut().push(target);
        if let Some(e) = self.fail.borrow().clone() {
            return Err(e);
        }
        Ok(self.tree.borrow().clone())
    }
    fn act(&mut self, _target: TargetBinding, element: &AxElement, action: &AxAction) -> Result<&'static str, String> {
        let name = element.title.clone().or(element.label.clone()).unwrap_or_default();
        self.acted.borrow_mut().push((name, action.clone()));
        Ok(match action {
            AxAction::Press => "ax-press",
            AxAction::Focus => "ax-focus",
            AxAction::Insert(_) => "ax-insert",
        })
    }
}

/// Records what would be posted and what the agent would hold. `fail_after`
/// makes the next post stop after that many events, like a SendInput call
/// that Windows cuts short; the fake then releases, as a real backend must.
#[derive(Default)]
pub struct FakeInput {
    pub posted: Rc<RefCell<Vec<(Mode, PlannedEvent)>>>,
    pub held: Rc<RefCell<Held>>,
    /// Every release, with what it let go of.
    pub released: Rc<RefCell<Vec<Vec<String>>>>,
    pub fail_after: Rc<RefCell<Option<usize>>>,
}

impl Input for FakeInput {
    fn name(&self) -> &'static str {
        "fake"
    }
    fn post(
        &mut self,
        events: &[PlannedEvent],
        mode: Mode,
        target: Option<TargetBinding>,
    ) -> Result<&'static str, String> {
        assert!(
            !mode.posts_nothing(),
            "dry-run and guide must never reach an input backend"
        );
        let cut = self.fail_after.borrow_mut().take();
        for e in events.iter().take(cut.unwrap_or(usize::MAX)) {
            self.posted.borrow_mut().push((mode, e.clone()));
            self.held.borrow_mut().apply(e);
        }
        if cut.is_some_and(|n| n < events.len()) {
            self.release_all()?;
            return Err("input: blocked part way (fake)".into());
        }
        Ok(if mode == Mode::Background && target.is_some() {
            "pid-events"
        } else {
            "hid-events"
        })
    }
    fn held(&self) -> Vec<String> {
        self.held.borrow().names()
    }
    fn release_all(&mut self) -> Result<Vec<String>, String> {
        let ups = self.held.borrow().release_events();
        self.release_with(ups)
    }
    fn let_go(&mut self) -> Result<Vec<String>, String> {
        let ups = self.held.borrow().let_go_events();
        self.release_with(ups)
    }
}

impl FakeInput {
    fn release_with(&mut self, ups: Vec<PlannedEvent>) -> Result<Vec<String>, String> {
        let names = self.held.borrow().names();
        let mode = self.posted.borrow().last().map(|(m, _)| *m).unwrap_or(Mode::Drive);
        self.posted.borrow_mut().extend(ups.into_iter().map(|e| (mode, e)));
        self.held.borrow_mut().clear();
        self.released.borrow_mut().push(names.clone());
        Ok(names)
    }
}

#[derive(Default, Clone)]
pub struct FakeProbe {
    pub alive: Rc<RefCell<HashMap<u32, u64>>>,
}

impl ProcessProbe for FakeProbe {
    fn start_time(&self, pid: u32) -> Option<u64> {
        self.alive.borrow().get(&pid).copied()
    }
}

/// Handles to inspect the fakes after they are boxed into `Backends`.
pub struct FakeHandles {
    pub grabs: Rc<RefCell<u32>>,
    pub tree: Rc<RefCell<Vec<AxNode>>>,
    pub acted: Rc<RefCell<Vec<(String, AxAction)>>>,
    pub ax_reads: Rc<RefCell<Vec<TargetBinding>>>,
    pub ax_fail: Rc<RefCell<Option<String>>>,
    pub posted: Rc<RefCell<Vec<(Mode, PlannedEvent)>>>,
    pub held: Rc<RefCell<Held>>,
    pub released: Rc<RefCell<Vec<Vec<String>>>>,
    pub fail_after: Rc<RefCell<Option<usize>>>,
    pub alive: Rc<RefCell<HashMap<u32, u64>>>,
    pub password_managers: Rc<RefCell<Vec<[f64; 4]>>>,
    pub password_manager_targets: Rc<RefCell<Vec<Option<u32>>>>,
    pub plans: Rc<RefCell<Vec<CapturePlan>>>,
    pub opens_during_grab: Rc<RefCell<Vec<[f64; 4]>>>,
    pub hidden: Rc<RefCell<Vec<Vec<[f64; 4]>>>>,
}

/// Fake backends. `target` makes the fake capture report frames from that
/// app instance and lists one window for it; it is also alive in the probe.
pub fn backends(target: Option<TargetBinding>) -> (Backends, FakeHandles) {
    let mut capture = FakeCapture::new();
    let probe = FakeProbe::default();
    if let Some(t) = target {
        capture.owner = Some(t);
        capture.windows.push(WindowInfo {
            owner: t,
            rect: [100.0, 100.0, 800.0, 500.0],
            on_screen: true,
        });
        probe.alive.borrow_mut().insert(t.pid, t.start_time);
    }
    let ax = FakeAccessibility::default();
    let input = FakeInput::default();
    let handles = FakeHandles {
        grabs: capture.grabs.clone(),
        tree: ax.tree.clone(),
        acted: ax.acted.clone(),
        ax_reads: ax.reads.clone(),
        ax_fail: ax.fail.clone(),
        posted: input.posted.clone(),
        held: input.held.clone(),
        released: input.released.clone(),
        fail_after: input.fail_after.clone(),
        alive: probe.alive.clone(),
        password_managers: capture.password_managers.clone(),
        password_manager_targets: capture.password_manager_targets.clone(),
        plans: capture.plans.clone(),
        opens_during_grab: capture.opens_during_grab.clone(),
        hidden: capture.hidden.clone(),
    };
    (
        Backends {
            capture: Box::new(capture),
            ax: Box::new(ax),
            input: Box::new(input),
            probe: Box::new(probe),
        },
        handles,
    )
}

/// A clipboard in memory for `paste` tests: formats as (id, bytes). The
/// agent's text goes on as CF_UNICODETEXT (13) with the private markers.
#[derive(Debug, Default)]
pub struct FakeClipboard {
    pub formats: Vec<(u32, Vec<u8>)>,
    /// `save` refuses with this (a busy clipboard, a bitmap handle, ...).
    pub refuse_save: Option<crate::paste::SaveRefused>,
    pub fail_put: bool,
    pub fail_put_back: bool,
    /// Every text `put_private_text` was given.
    pub private_puts: Vec<String>,
    /// The cap the last `save` was given.
    pub cap_seen: std::cell::Cell<usize>,
    /// Saved copies not yet freed (dropped or handed back).
    pub live_saves: Rc<std::cell::Cell<usize>>,
}

/// The markers that keep the agent's text out of history, cloud sync and monitors.
pub const FAKE_PRIVATE_MARKER: u32 = 0xC0DE;

/// A saved clipboard; counts itself in `live_saves` until dropped.
#[derive(Debug)]
pub struct FakeSaved {
    pub formats: Vec<(u32, Vec<u8>)>,
    live: Rc<std::cell::Cell<usize>>,
}

impl Drop for FakeSaved {
    fn drop(&mut self) {
        self.live.set(self.live.get() - 1);
    }
}

impl FakeClipboard {
    pub fn holding(formats: Vec<(u32, Vec<u8>)>) -> Self {
        FakeClipboard {
            formats,
            ..Default::default()
        }
    }
    /// The agent's text (or its private marker) is on the clipboard.
    pub fn holds_agent_text(&self) -> bool {
        self.formats.iter().any(|(f, _)| *f == FAKE_PRIVATE_MARKER)
    }
}

impl crate::paste::Clipboard for FakeClipboard {
    type Saved = FakeSaved;
    fn save(&mut self, max_bytes: usize) -> Result<FakeSaved, crate::paste::SaveRefused> {
        self.cap_seen.set(max_bytes);
        if let Some(why) = self.refuse_save.clone() {
            return Err(why);
        }
        if self.formats.iter().map(|(_, b)| b.len()).sum::<usize>() > max_bytes {
            return Err(crate::paste::SaveRefused::TooLarge);
        }
        self.live_saves.set(self.live_saves.get() + 1);
        Ok(FakeSaved {
            formats: self.formats.clone(),
            live: self.live_saves.clone(),
        })
    }
    fn put_private_text(&mut self, text: &str) -> Result<(), String> {
        self.formats.clear();
        if self.fail_put {
            return Err("SetClipboardData failed (fake)".into());
        }
        self.private_puts.push(text.to_string());
        let utf16: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        self.formats = vec![(13, utf16), (FAKE_PRIVATE_MARKER, vec![0; 4])];
        Ok(())
    }
    fn put_back(&mut self, saved: FakeSaved) -> Result<(), String> {
        if self.fail_put_back {
            return Err("OpenClipboard failed (fake)".into());
        }
        self.formats = saved.formats.clone();
        Ok(())
    }
    fn clear(&mut self) -> Result<(), String> {
        self.formats.clear();
        Ok(())
    }
}
