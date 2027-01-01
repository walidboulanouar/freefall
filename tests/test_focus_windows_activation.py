"""Exercise the Windows foreground lock without moving the real pointer."""

import ctypes
from ctypes import wintypes
from types import SimpleNamespace
from unittest.mock import Mock, call

import pytest

from freefall.act import focus


@pytest.fixture
def desktop(monkeypatch):
    monkeypatch.setattr("freefall.act.windows.WindowsBackend", Mock())
    user = Mock()
    user.GetForegroundWindow.return_value = 10
    user.GetWindowThreadProcessId.return_value = 3
    user.IsIconic.return_value = False
    user.SetForegroundWindow.return_value = True  # not proof of activation
    user.GetWindowRect.return_value = False
    w = SimpleNamespace(user32=user, kernel32=Mock(), ctypes=ctypes, wintypes=wintypes)
    w.kernel32.GetCurrentThreadId.return_value = 1
    monkeypatch.setattr(focus, "_win32", lambda: w)
    monkeypatch.setattr(focus, "sys", SimpleNamespace(platform="win32"))
    monkeypatch.setattr(focus, "time", Mock())
    app = focus.WindowsFrontApp()
    monkeypatch.setattr(app, "window_alive", Mock(return_value=True))
    return app, user


@pytest.mark.parametrize("stage", ["retry", "switch", "restore", "blocked"])
def test_escalate_only_until_foreground_readback(desktop, stage):
    app, user = desktop
    actions = []

    def attempt(name):
        actions.append(name)
        if name == stage:
            user.GetForegroundWindow.return_value = 20
        return True

    user.SetForegroundWindow.side_effect = lambda win: attempt("retry" if actions else "first")
    user.SwitchToThisWindow.side_effect = lambda win, alt: attempt("switch")
    user.ShowWindow.side_effect = lambda win, mode: attempt({6: "minimize", 9: "restore"}[mode])
    assert app.activate_window(20, 42) is (stage != "blocked")
    expected = ["first", "retry", "switch", "minimize", "restore"]
    assert actions == (expected if stage == "blocked" else expected[: expected.index(stage) + 1])
    assert user.AttachThreadInput.call_args_list == [call(1, 3, True), call(1, 3, False)] * 2
    if "switch" in actions:
        user.SwitchToThisWindow.assert_called_once_with(20, True)


def test_delayed_activation_after_declined_request(desktop):
    app, user = desktop
    user.SetForegroundWindow.return_value = False
    focus.time.sleep.side_effect = lambda delay: setattr(user.GetForegroundWindow, "return_value", 20)
    assert app.activate_window(20, 42)
    user.SetForegroundWindow.assert_called_once_with(20)
    user.SwitchToThisWindow.assert_not_called()


@pytest.mark.parametrize("case", ["success", "ignored", "covered", "control", "changed"])
def test_last_resort_only_clicks_visible_caption_once(desktop, monkeypatch, case):
    from freefall.act import windows

    app, user = desktop
    backend = Mock()
    monkeypatch.setattr(windows, "WindowsBackend", lambda: backend)
    backend._move_inputs.return_value = []

    def rect(win, out):
        out._obj.left, out._obj.top, out._obj.right, out._obj.bottom = -800, 0, 0, 600
        return True

    def hit_test(win, msg, flags, coords, options, timeout, result):
        result._obj.value = 1 if case == "control" else 2
        return 1

    def dispatch(inputs):
        if case == "success":
            user.GetForegroundWindow.return_value = 20

    user.GetWindowRect.side_effect = rect
    user.WindowFromPoint.return_value = 21
    user.GetAncestor.side_effect = lambda child, mode: (
        10
        if case == "covered"
        or user.GetAncestor.call_count == 1
        or (case == "changed" and user.GetAncestor.call_count > 2)
        else 20
    )
    user.SendMessageTimeoutW.side_effect = hit_test
    backend._dispatch.side_effect = dispatch
    assert app.activate_window(20, 42) is (case == "success")
    assert user.GetAncestor.call_count >= 2
    assert all(c == call(21, 2) for c in user.GetAncestor.call_args_list)
    if case in ("success", "ignored"):
        backend._dispatch.assert_called_once()
        assert [i.mi.dwFlags for i in backend._dispatch.call_args.args[0]] == [2, 4]
        x, y = backend._move_inputs.call_args.args
        assert -800 < x < 0 and x != user.WindowFromPoint.call_args_list[0].args[0].x
        assert 0 < y < 40
    else:
        backend._dispatch.assert_not_called()


def test_non_windows_never_touches_user32(desktop):
    app, user = desktop
    focus.sys.platform = "darwin"
    assert not app.activate_window(20, 42)
    assert not user.mock_calls
