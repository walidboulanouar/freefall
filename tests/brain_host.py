"""Run the brain's host-dependent parts as on one OS, whatever OS runs the tests.

A client only talks to a brain on its own machine (loopback), so a macOS
client's gate always reads key names like a Mac brain and a Windows client's
like a Windows brain. The brain follows the machine it runs on for its own OS (platforms.own_platform
for a local run and the client-default platforms.local_platform) and key names
(act/keys.py reads "delete" as forward delete on Windows). Gate and hold tests
set both with `as_brain_host`, so a macOS shortcut test checks the same thing
on a Mac, Linux and Windows runner (tests/conftest.py checks it).
"""

from __future__ import annotations

import sys
import types

# What sys.platform says on each OS the brain runs on.
SYS_PLATFORM = {"macos": "darwin", "windows": "win32", "linux": "linux"}

# The host the running test chose with as_brain_host; None: the machine's own.
HOST: str | None = None


def as_brain_host(monkeypatch, platform: str) -> None:
    """Make the brain read key names and its own OS as on `platform`."""
    import freefall.act.keys as keys
    import freefall.brain.prompt as prompt
    import freefall.platforms as platforms

    name = SYS_PLATFORM[platform]
    monkeypatch.setattr(sys.modules[__name__], "HOST", platform)
    own = "windows" if name == "win32" else "macos"  # as platforms.local_platform decides
    monkeypatch.setattr(keys, "sys", types.SimpleNamespace(platform=name))
    monkeypatch.setattr(platforms, "local_platform", lambda: own)
    monkeypatch.setattr(platforms, "own_platform", lambda: platform)
    monkeypatch.setattr(prompt, "local_platform", lambda: own)  # imported by name there


def pinned() -> bool:
    """Does the brain read key names like a chosen OS rather than the one
    running the test (as_brain_host, or a test's own sys for act/keys.py)?"""
    import freefall.act.keys as keys

    return keys.sys is not sys


def reads_windows_keys() -> bool:
    """Does the brain read key names like a Windows brain right now?"""
    import freefall.act.keys as keys

    return keys.sys.platform == "win32"
