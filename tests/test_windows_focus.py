"""Windows front-app reader and activator (`WinFrontApp`) offline tests."""

from __future__ import annotations

import ctypes

from freefall.act.focus import WinFrontApp, WinTarget, bring_to_front


class FakeUser32:
    def __init__(self, windows: dict[int, dict], fg: int | None = None):
        self.windows = windows
        self.fg = fg
        self.activated: list[int] = []
        self.restored: list[tuple[int, int]] = []

    def GetForegroundWindow(self):
        return self.fg or 0

    def IsWindow(self, hwnd):
        return int(bool(hwnd and hwnd in self.windows))

    def IsWindowVisible(self, hwnd):
        return int(bool(hwnd in self.windows and self.windows[hwnd].get("visible", True)))

    def IsIconic(self, hwnd):
        return int(bool(hwnd in self.windows and self.windows[hwnd].get("iconic", False)))

    def ShowWindow(self, hwnd, cmd):
        self.restored.append((hwnd, cmd))
        if hwnd in self.windows:
            self.windows[hwnd]["iconic"] = False
        return 1

    def SetForegroundWindow(self, hwnd):
        self.activated.append(hwnd)
        if hwnd in self.windows and self.windows[hwnd].get("obeys", True):
            self.fg = hwnd
            return 1
        return 0

    def GetWindowThreadProcessId(self, hwnd, pid_ptr):
        info = self.windows.get(hwnd)
        if not info:
            return 0
        ctypes.cast(pid_ptr, ctypes.POINTER(ctypes.c_ulong))[0] = info["pid"]
        return info.get("tid", 100)

    def GetWindowTextW(self, hwnd, buf, max_count):
        title = self.windows.get(hwnd, {}).get("title", "")[: max_count - 1]
        buf.value = title
        return len(title)


class FakeKernel32:
    def __init__(self, paths: dict[int, str]):
        self.paths = paths
        self.closed: list[int] = []

    def OpenProcess(self, access, inherit, pid):
        return pid if pid in self.paths else 0

    def QueryFullProcessImageNameW(self, handle, flags, buf, size_ptr):
        path = self.paths.get(handle)
        if not path:
            return 0
        buf.value = path
        ctypes.cast(size_ptr, ctypes.POINTER(ctypes.c_ulong))[0] = len(path)
        return 1

    def CloseHandle(self, handle):
        self.closed.append(handle)
        return 1


def test_win_front_app_reads_pid_bundle_and_sanitized_title():
    u32 = FakeUser32(
        {
            10: {"pid": 501, "title": "Untitled - Notepad\x1b[2J" + ("x" * 80)},
            20: {"pid": 502, "title": "Windows PowerShell"},
        },
        fg=10,
    )
    k32 = FakeKernel32({501: r"C:\Windows\System32\notepad.exe"})
    front = WinFrontApp(user32=u32, kernel32=k32)

    assert front.front_pid() == WinTarget(10, 501, 100)
    assert front.bundle_id(WinTarget(10, 501, 100)) == "windows.notepad"
    assert 501 in k32.closed
    name = front.app_name(WinTarget(10, 501, 100))
    assert name is not None and len(name) == 60 and "\x1b" not in name
    assert not front.open_app(WinTarget(10, 501, 100))


def test_win_front_app_activates_and_restores_minimized_target():
    u32 = FakeUser32(
        {
            10: {"pid": 501, "title": "Notepad", "iconic": True},
            20: {"pid": 502, "title": "PowerShell"},
        },
        fg=20,
    )
    k32 = FakeKernel32({})
    front = WinFrontApp(user32=u32, kernel32=k32)

    target = WinTarget(10, 501, 100)
    assert bring_to_front(front, target, timeout_s=0.1, poll_s=0.05, sleep=lambda s: None) == "activate"
    assert u32.restored == [(10, 9)]
    assert u32.activated == [10]
    assert front.front_pid() == WinTarget(10, 501, 100)


def test_win_front_app_fails_closed_when_window_missing_or_refused():
    u32 = FakeUser32({20: {"pid": 502, "title": "PowerShell"}}, fg=20)
    k32 = FakeKernel32({})
    front = WinFrontApp(user32=u32, kernel32=k32)

    missing = WinTarget(99, 999, 100)
    assert bring_to_front(front, missing, timeout_s=0.1, poll_s=0.05, sleep=lambda s: None) is None
    assert front.bundle_id(missing) is None
    assert front.app_name(missing) is None


def test_same_process_and_thread_cannot_substitute_another_window():
    u32 = FakeUser32({11: {"pid": 501}, 10: {"pid": 501}, 20: {"pid": 502}}, fg=10)
    front = WinFrontApp(u32, FakeKernel32({}))
    target = front.front_pid()
    assert target == WinTarget(10, 501, 100)
    u32.fg = 11
    assert front.front_pid() != target
    assert bring_to_front(front, target, sleep=lambda _: None) == "activate"
    assert u32.activated == [10]
    u32.fg = 20
    del u32.windows[10]
    assert bring_to_front(front, target, sleep=lambda _: None) is None
    assert u32.activated == [10]


def test_reused_handle_hidden_window_and_unreadable_owner_are_refused():
    u32 = FakeUser32({10: {"pid": 501}, 20: {"pid": 502}}, fg=10)
    front = WinFrontApp(u32, FakeKernel32({501: r"C:\Windows\notepad.exe"}))
    target = front.front_pid()
    assert target is not None
    u32.fg = 20
    for info in ({"pid": 503}, {"pid": 501, "tid": 77}, {"pid": 501, "visible": False}, {"pid": 501, "tid": 0}):
        u32.windows[10] = info
        assert bring_to_front(front, target, sleep=lambda _: None) is None
        assert front.bundle_id(target) is None
        assert front.app_name(target) is None
    assert u32.activated == []


def test_activation_refusal_and_false_success_do_not_pass_readback():
    u32 = FakeUser32({10: {"pid": 501, "obeys": False}, 20: {"pid": 502}}, fg=20)
    front = WinFrontApp(u32, FakeKernel32({}))
    target = WinTarget(10, 501, 100)
    assert bring_to_front(front, target, sleep=lambda _: None) is None
    u32.SetForegroundWindow = lambda hwnd: 1
    assert bring_to_front(front, target, sleep=lambda _: None) is None
    assert u32.fg == 20


def test_window_replaced_during_restore_is_not_activated():
    class ReplacingUser32(FakeUser32):
        def ShowWindow(self, hwnd, cmd):
            self.windows[hwnd]["tid"] = 101
            return 1

    u32 = ReplacingUser32({10: {"pid": 501, "iconic": True}, 20: {"pid": 502}}, fg=20)
    front = WinFrontApp(u32, FakeKernel32({}))
    assert bring_to_front(front, WinTarget(10, 501, 100), sleep=lambda _: None) is None
    assert u32.activated == []


def test_confirmation_readback_rejects_a_sibling_window_after_activation():
    # Simulate the terminal taking focus for approval. Activation succeeds,
    # but another window of the same process takes focus before readback.
    u32 = FakeUser32({10: {"pid": 501}, 11: {"pid": 501}, 20: {"pid": 502}}, fg=10)
    front = WinFrontApp(u32, FakeKernel32({}))
    target = front.front_pid()
    assert target is not None
    u32.fg = 20

    def switch_window(_seconds):
        u32.fg = 11

    assert bring_to_front(front, target, sleep=switch_window) is None
    assert u32.activated == [10]
    assert front.front_pid() == WinTarget(11, 501, 100)
