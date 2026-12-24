"""Bring the target app back to the front before keyboard input (issue #236).

The CLI posts keys to whichever app has focus. To answer a terminal
confirmation the user brings the terminal forward (cmd-tab or a click), so
after the prompt an approved `type` or `press` would land in the terminal.
The brain records the app in front when a prompt opens and, before the next
keyboard line, activates it again and checks it is frontmost
(`bring_to_front`); if it cannot, the line is refused and nothing is typed.

On macOS, activation is asked of AppKit first; `activateWithOptions_` is deprecated
from macOS 14 and may be declined for a process that is not an app with a
main run loop (the CLI), so when the target is not read back in front the
app is opened by its bundle id (`/usr/bin/open -b`) and read back again.

On macOS, the frontmost app is read from LaunchServices (`lsappinfo`),
which is always current: NSWorkspace's frontmostApplication is refreshed on
the main run loop, which the CLI does not run, so it can be stale.

On Windows, keep the window handle and its owning process and thread IDs
together. Two windows can share a process or even a thread. Reopening an
app cannot restore a specific window, so Windows has no launch fallback.
This checks the top-level window before dispatch. It cannot distinguish
tabs or controls within that window or prevent later focus changes.

Other platforms have no reader (make_front_app returns None).
"""

from __future__ import annotations

import ntpath
import re
import subprocess
import sys
import time
from typing import Callable, NamedTuple, Protocol, TypeVar

LSAPPINFO = "/usr/bin/lsappinfo"
OPEN = "/usr/bin/open"
# NSApplicationActivateIgnoringOtherApps
ACTIVATE_IGNORING_OTHER_APPS = 1 << 1
# How long the target app has to become frontmost after it is activated.
REFOCUS_TIMEOUT_S = 1.0
REFOCUS_POLL_S = 0.05
_PID = re.compile(r'"pid"\s*=\s*(\d+)')
# A bundle id as `open -b` takes it; anything else (NULL, an option-like
# string) is not passed on.
_BUNDLE = re.compile(r'"CFBundleIdentifier"\s*=\s*"([A-Za-z0-9][A-Za-z0-9.\-]*)"')
_NAME = re.compile(r'"LSDisplayName"\s*=\s*"(.*)"\s*$', re.M)
PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
SW_RESTORE = 9


# The brain compares these values across confirmation and dispatch. A Windows
# PID alone cannot distinguish two top-level windows owned by the same app.
class WinTarget(NamedTuple):
    hwnd: int
    pid: int
    tid: int


Target = TypeVar("Target")


class FrontApp(Protocol[Target]):
    def front_pid(self) -> Target | None:
        """The frontmost target identity, or None if it cannot be read."""

    def activate(self, pid: Target) -> bool:
        """Ask for the recorded target to come to the front."""

    def open_app(self, pid: Target) -> bool:
        """Try the platform fallback, if supported."""

    def bundle_id(self, pid: Target) -> str | None:
        """The app's bundle id, None if it cannot be read."""

    def app_name(self, pid: Target) -> str | None:
        """The app's display name, None if it cannot be read."""


class MacFrontApp:
    def _run(self, *args: str) -> str:
        return subprocess.run([LSAPPINFO, *args], capture_output=True, text=True, timeout=2, check=False).stdout.strip()

    def front_pid(self) -> int | None:
        try:
            asn = self._run("front")
            if not asn:
                return None
            m = _PID.search(self._run("info", "-only", "pid", asn))
        except Exception:
            return None
        return int(m.group(1)) if m else None

    def activate(self, pid: int) -> bool:
        try:
            from AppKit import NSRunningApplication

            app = NSRunningApplication.runningApplicationWithProcessIdentifier_(pid)
            return bool(app is not None and app.activateWithOptions_(ACTIVATE_IGNORING_OTHER_APPS))
        except Exception:
            return False

    def bundle_id(self, pid: int) -> str | None:
        try:
            m = _BUNDLE.search(self._run("info", "-only", "bundleid", f"#{pid}"))
        except Exception:
            return None
        return m.group(1) if m else None

    def app_name(self, pid: int) -> str | None:
        """The display name for a prompt: control characters dropped, at
        most 60 characters."""
        try:
            m = _NAME.search(self._run("info", "-only", "name", f"#{pid}"))
        except Exception:
            return None
        if not m:
            return None
        name = "".join(ch for ch in m.group(1) if ch.isprintable())[:60].strip()
        return name or None

    def open_app(self, pid: int) -> bool:
        """`/usr/bin/open -b <bundle id>`: a fixed argv, no shell. If several
        instances share the bundle id, another may come forward; the caller
        reads the front app back by pid, so that fails closed."""
        bundle = self.bundle_id(pid)
        if bundle is None:
            return False
        try:
            done = subprocess.run([OPEN, "-b", bundle], capture_output=True, text=True, timeout=5, check=False)
        except Exception:
            return False
        return done.returncode == 0


class WinFrontApp:
    """Windows frontmost-window reader and activator using Win32 APIs."""

    def __init__(self, user32=None, kernel32=None):
        self._user32 = user32
        self._kernel32 = kernel32

    def _bind(self):
        """Delay Windows DLL access until use so offline factory tests are portable."""
        if self._user32 is not None and self._kernel32 is not None:
            return
        import ctypes
        from ctypes import wintypes

        u32 = ctypes.WinDLL("user32", use_last_error=True)
        u32.GetForegroundWindow.restype = wintypes.HWND
        u32.IsWindow.argtypes = [wintypes.HWND]
        u32.IsWindow.restype = wintypes.BOOL
        u32.IsWindowVisible.argtypes = [wintypes.HWND]
        u32.IsWindowVisible.restype = wintypes.BOOL
        u32.IsIconic.argtypes = [wintypes.HWND]
        u32.IsIconic.restype = wintypes.BOOL
        u32.ShowWindow.argtypes = [wintypes.HWND, ctypes.c_int]
        u32.ShowWindow.restype = wintypes.BOOL
        u32.SetForegroundWindow.argtypes = [wintypes.HWND]
        u32.SetForegroundWindow.restype = wintypes.BOOL
        u32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
        u32.GetWindowThreadProcessId.restype = wintypes.DWORD
        u32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
        u32.GetWindowTextW.restype = ctypes.c_int

        k32 = ctypes.WinDLL("kernel32", use_last_error=True)
        k32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
        k32.OpenProcess.restype = wintypes.HANDLE
        k32.QueryFullProcessImageNameW.argtypes = [
            wintypes.HANDLE,
            wintypes.DWORD,
            wintypes.LPWSTR,
            ctypes.POINTER(wintypes.DWORD),
        ]
        k32.QueryFullProcessImageNameW.restype = wintypes.BOOL
        k32.CloseHandle.argtypes = [wintypes.HANDLE]
        k32.CloseHandle.restype = wintypes.BOOL

        self._kernel32 = k32
        self._user32 = u32

    def _identity(self, hwnd: int | None) -> WinTarget | None:
        if not hwnd:
            return None
        try:
            import ctypes
            from ctypes import wintypes

            self._bind()
            if not self._user32.IsWindow(hwnd) or not self._user32.IsWindowVisible(hwnd):
                return None
            pid = wintypes.DWORD()
            tid = self._user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
            return WinTarget(int(hwnd), pid.value, int(tid)) if tid and pid.value else None
        except Exception:
            return None

    def _valid(self, target: WinTarget) -> bool:
        return isinstance(target, WinTarget) and self._identity(target.hwnd) == target

    def front_pid(self) -> WinTarget | None:
        """Return the complete window identity for the shared refocus checks."""
        try:
            self._bind()
            hwnd = self._user32.GetForegroundWindow()
            target = self._identity(hwnd)
            return target if target and self._user32.GetForegroundWindow() == hwnd else None
        except Exception:
            return None

    def activate(self, pid: WinTarget) -> bool:
        if not self._valid(pid):
            return False
        try:
            if self.front_pid() == pid:
                return True
            if self._user32.IsIconic(pid.hwnd):
                if not self._valid(pid):
                    return False
                self._user32.ShowWindow(pid.hwnd, SW_RESTORE)
            # Restoring a window can run application code. Check again before activation.
            if not self._valid(pid):
                return False
            return self.front_pid() == pid or bool(self._user32.SetForegroundWindow(pid.hwnd))
        except Exception:
            return False

    def open_app(self, pid: WinTarget) -> bool:
        # A new instance cannot be the previously approved window.
        return False

    def bundle_id(self, pid: WinTarget) -> str | None:
        if not self._valid(pid):
            return None
        try:
            import ctypes
            from ctypes import wintypes

            handle = self._kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, pid.pid)
            if not handle:
                return None
            try:
                size = wintypes.DWORD(1024)
                buf = ctypes.create_unicode_buffer(1024)
                if not self._kernel32.QueryFullProcessImageNameW(handle, 0, buf, ctypes.byref(size)):
                    return None
                stem = ntpath.splitext(ntpath.basename(buf.value))[0].lower()
                clean = re.sub(r"[^a-z0-9._\-]", "", stem)
                return f"windows.{clean}" if clean and self._valid(pid) else None
            finally:
                self._kernel32.CloseHandle(handle)
        except Exception:
            return None

    def app_name(self, pid: WinTarget) -> str | None:
        if not self._valid(pid):
            return None
        try:
            import ctypes

            buf = ctypes.create_unicode_buffer(512)
            self._user32.GetWindowTextW(pid.hwnd, buf, 512)
            name = "".join(ch for ch in buf.value if ch.isprintable())[:60].strip()
            return name if name and self._valid(pid) else None
        except Exception:
            return None


def bring_to_front(
    front: FrontApp[Target],
    pid: Target,
    timeout_s: float = REFOCUS_TIMEOUT_S,
    poll_s: float = REFOCUS_POLL_S,
    sleep: Callable[[float], None] = time.sleep,
) -> str | None:
    """Return how the target came forward only after reading its identity back.

    A successful activation request alone does not prove the target is in
    front. Return None if neither activation nor the fallback is verified.
    """
    if pid is None:
        return None
    if front.front_pid() == pid:
        return "already"

    def read_back() -> bool:
        for _ in range(max(1, round(timeout_s / poll_s))):
            sleep(poll_s)
            if front.front_pid() == pid:
                return True
        return False

    if front.activate(pid) and read_back():
        return "activate"
    if front.open_app(pid) and read_back():
        return "open"
    return None


def make_front_app() -> FrontApp[int] | FrontApp[WinTarget] | None:
    if sys.platform == "darwin":
        return MacFrontApp()
    if sys.platform == "win32":
        return WinFrontApp()
    return None
