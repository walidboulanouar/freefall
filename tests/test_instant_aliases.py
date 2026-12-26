"""Offline tests for macOS app-bundle/folder lookup and unambiguous instant open aliases."""

from __future__ import annotations

from pathlib import Path

import pytest

from freefall import instant


def _touch_app(root: Path, app_name: str) -> None:
    (root / app_name).mkdir(parents=True, exist_ok=True)


def test_app_or_folder_exists_checks_bundles_folders_and_urls(tmp_path: Path):
    apps = tmp_path / "Applications"
    home = tmp_path / "home"
    (home / "Downloads").mkdir(parents=True)
    _touch_app(apps, "Google Chrome.app")
    _touch_app(apps, "System Settings.app")

    assert instant.app_or_folder_exists("Google Chrome", home=home, app_dirs=(apps,))
    assert instant.app_or_folder_exists("google chrome.app", home=home, app_dirs=(apps,))
    assert instant.app_or_folder_exists("downloads", home=home, app_dirs=(apps,))
    assert instant.app_or_folder_exists("~/Downloads", home=home, app_dirs=(apps,))
    assert instant.app_or_folder_exists("https://example.com", home=home, app_dirs=(apps,))
    assert not instant.app_or_folder_exists("YouTube", home=home, app_dirs=(apps,))
    assert not instant.app_or_folder_exists("Bad/Name", home=home, app_dirs=(apps,))
    assert not instant.app_or_folder_exists("", home=home, app_dirs=(apps,))
    assert not instant.app_or_folder_exists("Chrome\x00evil", home=home, app_dirs=(apps,))


@pytest.mark.parametrize(
    "spoken, alias",
    [
        ("Chrome", "Google Chrome"),
        ("Settings", "System Settings"),
        ("preferences", "System Settings"),
        ("vscode", "Visual Studio Code"),
        ("vs code", "Visual Studio Code"),
        ("calc", "Calculator"),
    ],
)
def test_resolve_open_target_maps_installed_macos_aliases(spoken: str, alias: str):
    installed = {alias}
    assert instant.resolve_open_target(spoken, platform="macos", exists_fn=lambda n: n in installed) == alias
    assert instant.resolve_open_target(spoken, platform="macos", exists_fn=lambda n: False) is None
    # Off macOS, target passes through untouched.
    assert instant.resolve_open_target(spoken, platform="windows", exists_fn=lambda n: False) == spoken


def test_resolve_open_target_prefers_exact_name_over_alias():
    installed = {"Settings", "System Settings"}
    assert instant.resolve_open_target("Settings", platform="macos", exists_fn=lambda n: n in installed) == "Settings"


def test_match_rewrites_installed_alias_and_preserves_default_unverified_behavior():
    installed = {"Google Chrome", "System Settings"}
    exists = lambda n: n in installed  # noqa: E731

    assert instant.match("open Chrome", platform="macos", app_exists=exists) == instant.Intent(
        "open", text="Google Chrome"
    )
    assert instant.match("open Settings", platform="macos", app_exists=exists) == instant.Intent(
        "open", text="System Settings"
    )
    # Without verify_installed, unknown names stay unchanged (keeps existing client hints).
    assert instant.match("open YouTube", platform="macos", app_exists=exists) == instant.Intent("open", text="YouTube")
    # With verify_installed=True, non-installed names fall through to the model.
    assert instant.match("open YouTube", platform="macos", verify_installed=True, app_exists=exists) is None
    assert instant.match("open Chrome", platform="macos", verify_installed=True, app_exists=exists) == instant.Intent(
        "open", text="Google Chrome"
    )
    # If the alias itself is not installed, do not rewrite.
    assert instant.match("open Chrome", platform="macos", app_exists=lambda n: False) == instant.Intent(
        "open", text="Chrome"
    )
    # Off macOS, do not rewrite macOS aliases.
    assert instant.match("open Chrome", platform="linux", app_exists=exists) == instant.Intent("open", text="Chrome")
