//! UI Automation on the bound target only: ElementFromHandleBuildCache on each
//! of the target's top-level windows with one cache request (control view,
//! subtree), then `uia::to_ax`. Field values are read afterwards for plain
//! text fields only; a password field, and anything under one, is never read.
//!
//! A Store app is read from its CoreWindow (winlist::owner), never from the
//! frame host that draws every Store app.
//!
//! Acting never touches the pointer: InvokePattern, TogglePattern,
//! SelectionItemPattern, ExpandCollapsePattern, ValuePattern.SetValue and
//! SetFocus on the element the session picked from the table, and as the last
//! press choice LegacyIAccessible DoDefaultAction (classic Win32 controls with
//! none of those patterns). One action is chosen in `uia::plan_act`; never a
//! password field.
//!
//! The focused element for `client.state.ax_focus`: one
//! GetFocusedElementBuildCache per state (the element alone, no subtree),
//! kept only when it is the target's (the frontmost app's in full screen,
//! never a password manager's); its ancestors are read only when the focus
//! changed. Never a value.

use freefall_client_core::backend::{Accessibility, AxAction};
use freefall_client_core::privacy::{self, AxNode, FocusRead, TargetBinding};
use freefall_client_core::protocol::AxElement;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationCacheRequest, IUIAutomationElement, IUIAutomationExpandCollapsePattern,
    IUIAutomationInvokePattern, IUIAutomationLegacyIAccessiblePattern, IUIAutomationSelectionItemPattern,
    IUIAutomationTogglePattern, IUIAutomationTreeWalker, IUIAutomationValuePattern, TreeScope_Element,
    TreeScope_Subtree, UIA_AutomationIdPropertyId, UIA_BoundingRectanglePropertyId, UIA_ClassNamePropertyId,
    UIA_ControlTypePropertyId, UIA_ExpandCollapsePatternId, UIA_HasKeyboardFocusPropertyId, UIA_HelpTextPropertyId,
    UIA_InvokePatternId, UIA_IsDialogPropertyId, UIA_IsEnabledPropertyId, UIA_IsPasswordPropertyId,
    UIA_LegacyIAccessiblePatternId, UIA_NamePropertyId, UIA_NativeWindowHandlePropertyId, UIA_PROPERTY_ID,
    UIA_ProcessIdPropertyId, UIA_SelectionItemPatternId, UIA_TogglePatternId, UIA_ValuePatternId,
    UIA_WindowIsModalPropertyId,
};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
use windows::core::BSTR;

use super::probe;
use crate::uia::{self, Patterns, UiaAct, UiaElement, property};
use crate::winlist;

// The pure module's ids are the SDK's: checked when this compiles for Windows.
const _: () = {
    assert!(UIA_BoundingRectanglePropertyId.0 == property::BOUNDING_RECTANGLE);
    assert!(UIA_ProcessIdPropertyId.0 == property::PROCESS_ID);
    assert!(UIA_ControlTypePropertyId.0 == property::CONTROL_TYPE);
    assert!(UIA_NamePropertyId.0 == property::NAME);
    assert!(UIA_IsEnabledPropertyId.0 == property::IS_ENABLED);
    assert!(UIA_AutomationIdPropertyId.0 == property::AUTOMATION_ID);
    assert!(UIA_HelpTextPropertyId.0 == property::HELP_TEXT);
    assert!(UIA_IsPasswordPropertyId.0 == property::IS_PASSWORD);
    assert!(UIA_ClassNamePropertyId.0 == property::CLASS_NAME);
    assert!(UIA_WindowIsModalPropertyId.0 == property::WINDOW_IS_MODAL);
    assert!(UIA_IsDialogPropertyId.0 == property::IS_DIALOG);
    assert!(UIA_HasKeyboardFocusPropertyId.0 == property::HAS_KEYBOARD_FOCUS);
    assert!(UIA_NativeWindowHandlePropertyId.0 == property::NATIVE_WINDOW_HANDLE);
};

/// Bounds of one read, so a huge app cannot stall the session.
const MAX_NODES: usize = 3000;
const MAX_DEPTH: usize = 40;

fn err(what: &'static str) -> impl Fn(windows::core::Error) -> String {
    move |e| format!("uia: {what}: {e}")
}

/// A cached boolean property; false when it is not cached, not supported or
/// not a boolean.
unsafe fn cached_bool(e: &IUIAutomationElement, id: i32) -> bool {
    // SAFETY: a cached read on an element from this thread's UIA client.
    unsafe { e.GetCachedPropertyValue(UIA_PROPERTY_ID(id)) }
        .ok()
        .and_then(|v| bool::try_from(&v).ok())
        .unwrap_or(false)
}

/// A cached element's properties (no value, no children).
unsafe fn cached(e: &IUIAutomationElement) -> UiaElement {
    // SAFETY: cached reads on an element from this thread's UIA client.
    unsafe {
        let r = e.CachedBoundingRectangle().unwrap_or_default();
        UiaElement {
            control_type: e.CachedControlType().map(|c| c.0).unwrap_or(0), // unknown: "group", never listed as a control
            name: e.CachedName().map(|s| s.to_string()).unwrap_or_default(),
            automation_id: e.CachedAutomationId().map(|s| s.to_string()).unwrap_or_default(),
            help_text: e.CachedHelpText().map(|s| s.to_string()).unwrap_or_default(),
            is_enabled: e.CachedIsEnabled().map(|b| b.as_bool()).unwrap_or(false),
            is_password: e.CachedIsPassword().map(|b| b.as_bool()).unwrap_or(true), // unknown: treat as secret
            has_keyboard_focus: e.CachedHasKeyboardFocus().map(|b| b.as_bool()).unwrap_or(false),
            native_window: e.CachedNativeWindowHandle().map(|h| h.0 as isize).unwrap_or(0),
            process_id: e.CachedProcessId().unwrap_or(0) as u32,
            class_name: e.CachedClassName().map(|s| s.to_string()).unwrap_or_default(),
            is_dialog: cached_bool(e, property::IS_DIALOG),
            is_modal: cached_bool(e, property::WINDOW_IS_MODAL),
            // Screen rect; `tree` maps it to frame pixels.
            rect: [
                r.left as i64,
                r.top as i64,
                (r.right - r.left) as i64,
                (r.bottom - r.top) as i64,
            ],
            ..Default::default()
        }
    }
}

/// What tells one focused element from another without reading its
/// ancestors again: process, window, role, name, frame and secrecy.
type FocusKey = (u32, isize, i32, String, [i64; 4], bool);

fn focus_key(e: &UiaElement) -> FocusKey {
    (
        e.process_id,
        e.native_window,
        e.control_type,
        e.name.clone(),
        e.rect,
        e.is_password,
    )
}

pub struct WinAx {
    /// Background mode (#747): focus-stealing UIA actions are refused.
    background: bool,
    uia: IUIAutomation,
    cache: IUIAutomationCacheRequest,
    /// The same properties for one element (TreeScope_Element): the focus read.
    focus_cache: IUIAutomationCacheRequest,
    walker: IUIAutomationTreeWalker,
    /// The last focus read, for an unchanged focus (no ancestor walk).
    last_focus: Option<(FocusKey, TargetBinding, Option<FocusRead>)>,
    /// Live elements of the last read, indexed by `UiaElement::handle`.
    store: Vec<IUIAutomationElement>,
    last: Vec<UiaElement>,
}

impl WinAx {
    pub fn new(background: bool) -> Result<WinAx, String> {
        // SAFETY: COM is initialized (MTA) by win::init.
        unsafe {
            let uia: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).map_err(err("CUIAutomation"))?;
            let cache = uia.CreateCacheRequest().map_err(err("cache request"))?;
            for id in property::CACHED {
                cache.AddProperty(UIA_PROPERTY_ID(id)).map_err(err("cache property"))?;
            }
            for id in property::DIALOG {
                // An older system refuses IsDialog: the others still tell a dialog.
                let _ = cache.AddProperty(UIA_PROPERTY_ID(id));
            }
            cache.SetTreeScope(TreeScope_Subtree).map_err(err("tree scope"))?;
            cache
                .SetTreeFilter(&uia.ControlViewCondition().map_err(err("control view"))?)
                .map_err(err("tree filter"))?;
            let focus_cache = uia.CreateCacheRequest().map_err(err("cache request"))?;
            for id in property::CACHED {
                focus_cache
                    .AddProperty(UIA_PROPERTY_ID(id))
                    .map_err(err("cache property"))?;
            }
            for id in property::DIALOG {
                let _ = focus_cache.AddProperty(UIA_PROPERTY_ID(id));
            }
            focus_cache.SetTreeScope(TreeScope_Element).map_err(err("tree scope"))?;
            let walker = uia.ControlViewWalker().map_err(err("control view walker"))?;
            Ok(WinAx {
                background,
                uia,
                cache,
                focus_cache,
                walker,
                last_focus: None,
                store: Vec::new(),
                last: Vec::new(),
            })
        }
    }

    /// One cached element to the pure struct; its value read only when allowed.
    fn read(&mut self, e: &IUIAutomationElement, under_password: bool, depth: usize) -> Result<UiaElement, String> {
        // SAFETY: cached reads on an element from this thread's UIA client.
        unsafe {
            let mut out = UiaElement {
                handle: self.store.len(),
                ..cached(e)
            };
            let (control_type, is_password) = (out.control_type, out.is_password);
            self.store.push(e.clone());
            if uia::reads_value(control_type, is_password, under_password)
                && let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                && let Ok(v) = p.CurrentValue()
            {
                out.value = Some(uia::clip_value(&v.to_string()));
            }
            if depth < MAX_DEPTH
                && self.store.len() < MAX_NODES
                && let Ok(children) = e.GetCachedChildren()
            {
                let n = children.Length().unwrap_or(0);
                for i in 0..n {
                    if self.store.len() >= MAX_NODES {
                        break;
                    }
                    if let Ok(c) = children.GetElement(i) {
                        let child = self.read(&c, under_password || is_password, depth + 1)?;
                        out.children.push(child);
                    }
                }
            }
            Ok(out)
        }
    }

    fn patterns(e: &IUIAutomationElement) -> Patterns {
        // SAFETY: pattern queries on a live element; failures mean "not supported".
        unsafe {
            Patterns {
                invoke: e
                    .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                    .is_ok(),
                toggle: e
                    .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                    .is_ok(),
                selection_item: e
                    .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
                    .is_ok(),
                expand_collapse: e
                    .GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId)
                    .is_ok(),
                value: e
                    .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                    .is_ok(),
                default_action: e
                    .GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(UIA_LegacyIAccessiblePatternId)
                    .and_then(|p| p.CurrentDefaultAction())
                    .is_ok_and(|a| !a.is_empty()),
            }
        }
    }
}

fn map_rects(e: &mut UiaElement, region: [f64; 4], frame: [u32; 2]) {
    let r = e.rect;
    e.rect = uia::frame_rect([r[0] as f64, r[1] as f64, r[2] as f64, r[3] as f64], region, frame);
    for c in &mut e.children {
        map_rects(c, region, frame);
    }
}

impl Accessibility for WinAx {
    fn tree(&mut self, target: TargetBinding, region: [f64; 4], frame: [u32; 2]) -> Result<Vec<AxNode>, String> {
        self.store.clear();
        self.last.clear();
        if probe::start_time(target.pid) != Some(target.start_time) {
            return Err("uia: the target app exited".into());
        }
        // Only the target's own top-level windows: no other process is read.
        // File Explorer's desktop and taskbars are left out (winlist::ax_windows).
        let windows = probe::windows();
        let classes: Vec<(isize, String)> = winlist::paint_order(&windows, target)
            .into_iter()
            .rev()
            .map(|(hwnd, _)| (hwnd, probe::class_name(probe::hwnd(hwnd))))
            .collect();
        let classes: Vec<(isize, &str)> = classes.iter().map(|(h, c)| (*h, c.as_str())).collect();
        for hwnd in winlist::ax_windows(&classes) {
            // A Store app is read from its CoreWindow: the frame around it
            // belongs to the frame host, and to_ax drops other processes' nodes.
            let (pid, root) = probe::owner_of(probe::hwnd(hwnd));
            if pid != target.pid {
                continue; // changed owner between the list and the read
            }
            // SAFETY: a window of the target, checked just above.
            let root = match unsafe { self.uia.ElementFromHandleBuildCache(probe::hwnd(root), &self.cache) } {
                Ok(r) => r,
                Err(_) => continue, // closed between the list and the read
            };
            let mut e = self.read(&root, false, 0)?;
            map_rects(&mut e, region, frame);
            self.last.push(e);
        }
        // Keys in Background go to the target's focus window even while
        // another app is in front (UIA then reports no keyboard focus).
        if let Ok(h) = super::input::focus_window(target) {
            for e in &mut self.last {
                uia::mark_focus_window(e, h.0 as isize);
            }
        }
        let start = probe::memo_start_time();
        Ok(self.last.iter().map(|e| uia::to_ax(e, &start)).collect())
    }

    fn act(&mut self, target: TargetBinding, element: &AxElement, action: &AxAction) -> Result<&'static str, String> {
        let start = probe::memo_start_time();
        let found = uia::locate(&self.last, element, &start, target)
            .ok_or("stale_target")?
            .clone();
        let live = self.store.get(found.handle).ok_or("stale_target")?.clone();
        let mut e = found;
        e.patterns = Self::patterns(&live);
        // The current text, to append to (never read for a password field:
        // plan_act refuses those before anything is read or written).
        let current = if matches!(action, AxAction::Insert(_)) && !e.is_password {
            // SAFETY: ValuePattern on a live, non-password element of the target.
            unsafe {
                let p = live
                    .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                    .ok();
                if let Some(p) = &p
                    && p.CurrentIsReadOnly().map(|b| b.as_bool()).unwrap_or(true)
                {
                    return Err("bad_command: the field is read-only".into());
                }
                p.and_then(|p| p.CurrentValue().ok()).map(|v| v.to_string())
            }
        } else {
            None
        };
        let act = uia::plan_act(&e, action, current.as_deref(), self.background)?;
        // SAFETY: pattern calls on a live element of the bound target.
        unsafe {
            match &act {
                UiaAct::Invoke => live
                    .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                    .and_then(|p| p.Invoke()),
                UiaAct::Toggle => live
                    .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                    .and_then(|p| p.Toggle()),
                UiaAct::Select => live
                    .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
                    .and_then(|p| p.Select()),
                UiaAct::Expand => live
                    .GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId)
                    .and_then(|p| p.Expand()),
                UiaAct::DefaultAction => live
                    .GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(UIA_LegacyIAccessiblePatternId)
                    .and_then(|p| p.DoDefaultAction()),
                UiaAct::Focus => live.SetFocus(),
                UiaAct::SetValue(v) => live
                    .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                    .and_then(|p| p.SetValue(&BSTR::from(v.as_str()))),
            }
        }
        .map_err(err("act"))?;
        Ok(act.via())
    }

    fn focused(&mut self, target: Option<TargetBinding>) -> Result<Option<FocusRead>, String> {
        // Full screen: the app in front, unless it is a password manager
        // (never reported, as its windows are blacked out of frames).
        let (front, front_window) = match target {
            Some(_) => (None, 0),
            None => (self.frontmost(), foreground()),
        };
        let vault = |pid: u32| {
            probe::image_path(pid).is_some_and(|exe| privacy::is_password_manager(&exe, &probe::title(front_window)))
        };
        let alive = |t: TargetBinding| probe::start_time(t.pid) == Some(t.start_time);
        let Some(app) = uia::focus_app(target, front, &alive, &vault) else {
            return Ok(None);
        };
        // SAFETY: UIA reads through this thread's client; the element alone is cached.
        let mut found = unsafe { self.uia.GetFocusedElementBuildCache(&self.focus_cache) }
            .ok()
            .map(|e| (unsafe { cached(&e) }, e))
            .filter(|(c, _)| c.process_id == app.pid);
        if found.is_none()
            && self.background
            && target.is_some()
            && let Ok(h) = super::input::focus_window(app)
        {
            // Background keys go to the target's focus window while another
            // app is in front (Windows then reports that app's focus).
            // SAFETY: a window of the target (focus_window checks the owner).
            found = unsafe { self.uia.ElementFromHandleBuildCache(h, &self.focus_cache) }
                .ok()
                .map(|e| (unsafe { cached(&e) }, e));
        }
        let Some((props, element)) = found else {
            return Ok(None);
        };
        let key = focus_key(&props);
        if let Some((k, a, read)) = &self.last_focus
            && *k == key
            && *a == app
        {
            return Ok(read.clone());
        }
        // A new focus: its ancestors, for a title and the dialog around it.
        let mut ancestors = Vec::new();
        let mut at = element;
        while ancestors.len() < uia::FOCUS_ANCESTORS {
            // SAFETY: a parent read through this thread's client, the parent alone cached.
            let Ok(parent) = (unsafe { self.walker.GetParentElementBuildCache(&at, &self.focus_cache) }) else {
                break;
            };
            let p = unsafe { cached(&parent) };
            if p.process_id != app.pid {
                break; // the desktop, or a host of another process
            }
            ancestors.push(p);
            at = parent;
        }
        let read = uia::focus_read(&props, &ancestors, app);
        self.last_focus = Some((key, app, read.clone()));
        Ok(read)
    }

    fn frontmost(&mut self) -> Option<TargetBinding> {
        let h = foreground();
        if h == 0 {
            return None;
        }
        // A Store app's frame: the app inside it.
        let (pid, _) = probe::owner_of(probe::hwnd(h));
        probe::start_time(pid).map(|start_time| TargetBinding { pid, start_time })
    }
}

/// The foreground window (0: none).
fn foreground() -> isize {
    // SAFETY: a plain query.
    unsafe { GetForegroundWindow() }.0 as isize
}
