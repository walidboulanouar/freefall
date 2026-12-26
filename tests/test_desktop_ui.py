"""Reference-sized Windows widgets, rendered without a desktop or a real model."""

import sys

import pytest

pytestmark = pytest.mark.skipif(sys.platform != "win32", reason="Windows UI")


@pytest.fixture
def ui(monkeypatch, tmp_path):
    monkeypatch.setenv("QT_QPA_PLATFORM", "offscreen")
    pytest.importorskip("PySide6")
    from PySide6.QtCore import QEvent, QSettings
    from PySide6.QtWidgets import QApplication

    from clients.windows.desktop import window, onboarding
    from clients.windows.desktop import settings

    app = QApplication.instance() or QApplication([])
    app.setQuitOnLastWindowClosed(False)
    prefs = QSettings(str(tmp_path / "prefs.ini"), QSettings.IniFormat)
    monkeypatch.setattr(window, "preferences", lambda: prefs)
    monkeypatch.setattr(onboarding, "preferences", lambda: prefs)
    monkeypatch.setattr(settings, "load_config", lambda: settings.Config(data_dir=str(tmp_path)))
    monkeypatch.setattr(window, "running_apps", lambda: ["directory.exe"])
    monkeypatch.setattr(window.Panel, "shortcuts", lambda self: None)
    panel = window.Panel()
    panel.show()
    yield panel
    panel.poll.stop()
    panel.tray.hide()
    panel.companion.hide()
    panel.hide()
    panel.companion.deleteLater()
    panel.deleteLater()
    # Offscreen tests do not run QApplication.exec() to drain deferred deletions.
    app.sendPostedEvents(None, QEvent.DeferredDelete)


@pytest.mark.parametrize("choice, surface, card", [("Dark", "#1d1f26", "#15171c"), ("Light", "#ffffff", "#f2f3f5")])
def test_popover(ui, choice, surface, card):
    ui.select_theme(choice)
    assert ui.mode == "dry-run"
    assert ui.demo
    assert ui.editor.placeholderText() == "Ask Freefall to do something"
    assert ui.timeline.geometry().getRect() == (14, 197, 332, 170)
    ui.prefs.setValue("provider", "ollama:model")
    ui.refresh()
    ui.select_target("directory.exe")
    ui.choose("background")
    assert ui.group.checkedButton().text() == "Background"
    assert ui.hint.text() == "Works inside the target app. Your pointer stays put."
    ui.timeline.begin("Search for Jev")
    ui.busy(True)
    ui.handle("activity", {"cmd_id": "s1", "line": "click 24 68"})
    assert ui.timeline.steps[-1].state == "active"
    ui.handle("result", {"cmd_id": "s1", "ok": True, "error": ""})
    assert ui.timeline.steps[-1].state == "done"
    ui.set_status("Waiting for you")
    image = ui.grab().toImage()
    assert (image.width(), image.height()) == (360, 381)
    assert image.pixelColor(10, 90).name() == surface
    assert image.pixelColor(26, 205).name() == card
    assert ui.companion.status == "Waiting for you"
    assert ui.run_button.text() == "Stop"
    ui.busy(False)
    ui.choose("guide")
    assert ui.group.checkedButton().text() == "Guide"
    ui.choose("dry-run")
    ui.options.click()
    assert ui.menu.isVisible()
    assert "Share" in [action.text() for action in ui.menu.actions()]
    ui.menu.hide()


def test_drive_passes_clicks_through_companion(ui):
    from PySide6.QtCore import Qt

    ui.prefs.setValue("provider", "ollama:model")
    ui.refresh()
    ui.choose("drive")
    ui.busy(True)
    buddy = ui.companion
    for point in (ui.screen().geometry().center(), ui.screen().geometry().bottomRight()):
        buddy.point(point)
        buddy.flight.setCurrentTime(buddy.flight.duration())
        ui.set_status("Waiting for you")
        assert buddy.isVisible()
        assert buddy.windowFlags() & Qt.WindowTransparentForInput
    ui.busy(False)
    assert not buddy.windowFlags() & Qt.WindowTransparentForInput
    buddy.hide()
    ui.busy(True)
    ui.busy(False)
    assert not buddy.isVisible()


def test_model_errors_show_once_and_retain_failed_task(ui):
    from types import SimpleNamespace

    ui.prefs.setValue("provider", "ollama:g")
    ui.refresh()
    ui.worker = SimpleNamespace(result="Finished", deleteLater=lambda: None)
    ui.history = ["minimize the tab"]
    message = "Model call failed (ollama:g): HTTP 404 from localhost: model 'g' not found"
    ui.handle("task.updated", {"state": "stopped", "notes": [message, message]})
    ui.handle("error", {"message": "error: task stopped"})
    ui.finished()
    assert ui.status.text() == "Failed"
    assert ui.log.toPlainText().count("ollama list") == 1
    assert "task stopped" not in ui.log.toPlainText()
    assert ui.editor.text() == "minimize the tab"


def test_model_setup_is_staged(ui):
    from clients.windows.desktop.onboarding import Onboarding

    setup = Onboarding(ui, step=1)
    for _ in range(3):
        setup.primary.click()
    setup.show()
    assert setup.step == 4 and setup.title.text() == "Pick a model"
    assert (setup.width(), setup.height()) == (540, 502)
    setup.provider.setCurrentIndex(setup.provider.findData("ollama"))
    setup.model.setText("local")
    setup.primary.click()
    setup.primary.click()
    assert not ui.prefs.contains("provider")
    setup.primary.click()
    assert ui.prefs.value("provider") == "ollama:local"


def test_pick_model_routes_typed_task_to_drive(ui, monkeypatch):
    from clients.windows.desktop import window
    from clients.windows.desktop.onboarding import Onboarding
    from freefall.providers import get_provider

    def pick(dialog):
        dialog.provider.setCurrentIndex(dialog.provider.findData("ollama"))
        dialog.model.setText("vision:latest")
        dialog.primary.click()
        return dialog.result()

    calls = []
    monkeypatch.setattr(Onboarding, "exec", pick)
    monkeypatch.setattr(ui, "start_worker", lambda fn: fn(None))
    monkeypatch.setattr(window, "run_client", lambda binary, request, cfg, notify: calls.append((request, cfg)))
    monkeypatch.setattr(window, "use_keys", lambda cfg: cfg)
    ui.editor.setText("Open Calculator")
    assert ui.run_button.text() == "Model…"
    ui.submit()
    request, cfg = calls.pop()
    assert request.text == "Open Calculator"
    assert request.mode == "dry-run"
    assert not request.demo
    assert get_provider(cfg.provider, cfg).model == "vision:latest"
    assert ui.prefs.value("provider") == "ollama:vision:latest"
    ui.choose("drive")
    ui.editor.setText("Open Notepad")
    ui.submit()
    request, cfg = calls.pop()
    assert request.mode == "drive"
    assert request.provider == cfg.provider == "ollama:vision:latest"
    assert cfg.confirmations


def test_cancel_model_picker_preserves_task(ui, monkeypatch):
    monkeypatch.setattr(ui, "onboard", lambda: None)
    ui.editor.setText("Open Calculator")
    ui.submit()
    assert ui.worker is None
    assert ui.editor.text() == "Open Calculator"
    assert ui.demo


def test_model_changed_in_another_panel_requires_resubmission(ui):
    ui.editor.setText("Open Calculator")
    ui.prefs.setValue("provider", "ollama:vision:latest")
    ui.submit()
    assert ui.provider == "ollama:vision:latest"
    assert ui.worker is None
    assert ui.editor.text() == "Open Calculator"
    assert ui.run_button.text() == "Run task"


@pytest.mark.parametrize("action,seconds,accepted", [("cancel", 60, False), ("now", 0, False), ("now", 60, True)])
def test_explicit_approval(ui, action, seconds, accepted):
    from PySide6.QtWidgets import QPushButton
    from clients.windows.desktop.confirmation import Confirmation

    dialog = Confirmation("Press Search", ui.companion.anchor(), dark=ui.dark, seconds=seconds)
    dialog.show()
    assert not dialog.result()
    dialog.findChild(QPushButton, action).click()
    assert bool(dialog.result()) is accepted
    assert not dialog.isVisible()


def test_consecutive_approvals_update_only_the_current_step(ui):
    import asyncio
    from types import SimpleNamespace

    from PySide6.QtWidgets import QPushButton

    async def run():
        ui.worker = SimpleNamespace(cancelled=False)
        ui.timeline.begin("Search")
        ui.busy(True)
        for name in ("cancel", "now"):
            answer = asyncio.get_running_loop().create_future()
            ui.confirm("Press Search", answer, 30)
            assert ui.timeline.steps[-1].duration == "in 30 s"
            assert not answer.done()
            ui.prompt[0].findChild(QPushButton, name).click()
            async with asyncio.timeout(1):
                assert await answer == (name == "now")
        assert [step.state for step in ui.timeline.steps] == ["error", "done"]
        ui.worker = None

    asyncio.run(run())
