"""Freefall on Intel Macs: what the Intel brain leaves out, what its build adds,
and that every part of the project names the Intel app the same way. The build
scripts run here with stand-ins for the Mac tools; nothing is built."""

from __future__ import annotations

import os
import plistlib
import re
import shlex
import shutil
import subprocess
import sys
import tomllib
import types
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parent.parent
if not (ROOT / "scripts" / "dmg_brain.py").exists():
    pytest.skip("scripts/ not present", allow_module_level=True)
sys.path[:0] = [str(ROOT / "scripts"), str(ROOT / "scripts" / "ci"), str(Path(__file__).parent)]
try:
    import dmg_brain
    import fake_github
    import release_files
finally:
    del sys.path[:3]

from freefall import cli, update  # noqa: E402

PYPROJECT = ROOT / "pyproject.toml"
INTEL_DMG = "Freefall-macOS-intel.dmg"
needs_sh = pytest.mark.skipif(os.name == "nt" or not shutil.which("sh"), reason="needs sh")


# ------------------------------------------------------------------- brain
def test_the_intel_brain_is_the_same_brain_without_cryptography():
    silicon, intel = (dmg_brain.pinned(PYPROJECT, machine=chip) for chip in ("arm64", "x86_64"))
    assert set(silicon) - set(intel) == {"cryptography"}
    assert {**intel, "cryptography": silicon["cryptography"]} == silicon
    # One lock serves both, so its marker is what keeps cryptography off an Intel Mac.
    markers: dict[str, str] = {}
    lock = dmg_brain.parse_lock(dmg_brain.LOCK.read_text(encoding="utf-8"), markers)
    assert set(silicon) <= set(lock)
    assert markers["cryptography"] == "sys_platform != 'darwin' or platform_machine != 'x86_64'"


def test_uv_leaves_cryptography_out_where_the_pin_does():
    data = tomllib.loads(PYPROJECT.read_text(encoding="utf-8"))
    pin = [d for d in data["project"]["dependencies"] if d.startswith("cryptography")]
    assert data["tool"]["uv"]["override-dependencies"] == pin


def test_both_chips_run_the_same_python():
    silicon, intel = dmg_brain.RUNTIMES["arm64"], dmg_brain.RUNTIMES["x86_64"]
    assert (silicon["python"], silicon["release"]) == (intel["python"], intel["release"])
    assert silicon["asset"].replace("aarch64", "x86_64") == intel["asset"]
    assert silicon["sha256"] != intel["sha256"]


def test_the_smoke_test_imports_what_each_chip_has():
    assert "cryptography" in dmg_brain.smoke_code("arm64")
    assert "cryptography" not in dmg_brain.smoke_code("x86_64")
    assert "freefall.ed25519" in dmg_brain.smoke_code("x86_64")
    compile(dmg_brain.smoke_code("x86_64"), "smoke", "exec")
    compile(dmg_brain.CALLBACK_CODE, "callbacks", "exec")


@pytest.mark.parametrize("adhoc", [True, False])
def test_only_the_intel_brain_may_run_memory_it_wrote(tmp_path, adhoc):
    """Without this entitlement screen capture fails on Intel ("Cannot create
    libffi closure"); on Apple silicon it would only weaken the app."""
    allow = "com.apple.security.cs.allow-unsigned-executable-memory"
    files = {
        chip: plistlib.loads(dmg_brain.brain_entitlements(adhoc, tmp_path / chip, chip).read_bytes())
        for chip in dmg_brain.RUNTIMES
    }
    assert files["x86_64"].pop(allow) is True
    assert files["x86_64"] == files["arm64"]
    assert allow not in files["arm64"]


def test_the_microphone_check_does_not_need_pyobjcs_coremedia(monkeypatch):
    """Its 13.1 wheel cannot be imported on Intel, and AVFoundation's package imports it."""
    asked = []

    class AVCaptureDevice:
        @staticmethod
        def authorizationStatusForMediaType_(kind):
            asked.append(kind)
            return 3

    objc = types.ModuleType("objc")
    objc.loadBundle = lambda name, into, bundle_path, scan_classes: asked.append(bundle_path)
    objc.lookUpClass = {"AVCaptureDevice": AVCaptureDevice}.__getitem__
    monkeypatch.setitem(sys.modules, "objc", objc)
    for package in ("AVFoundation", "CoreMedia"):
        monkeypatch.setitem(sys.modules, package, None)  # importing it raises ImportError
    assert cli._microphone_access() == 3
    assert asked == ["/System/Library/Frameworks/AVFoundation.framework", "soun"]


# ------------------------------------------------------------------- names
def test_one_name_for_the_intel_app_everywhere():
    assert update.platform_id("Darwin", "x86_64") == "macos-x86_64"
    assert "macos-x86_64" in update.PLATFORMS and "macos-x86_64" in update.ASSET_KEYS
    assert fake_github.NAMES["macos-x86_64"] == INTEL_DMG
    assert INTEL_DMG in release_files.ALLOWED
    swift = (ROOT / "app/Sources/FreefallCore/UpdateCheck.swift").read_text(encoding="utf-8")
    chips = re.search(r'#if arch\(x86_64\)\n.*platform = "(.+)"\n\s*#else\n.*platform = "(.+)"\n\s*#endif', swift)
    assert chips and chips.groups() == ("macos-x86_64", "macos-arm64")
    for script in ("docs/install.sh", "scripts/build_dmg.sh", "scripts/check_dmg.sh"):
        assert INTEL_DMG in (ROOT / script).read_text(encoding="utf-8"), script


# ----------------------------------------------------------- build scripts
def stand_ins(folder: Path, **scripts: str) -> dict[str, str]:
    """An environment whose PATH has only these scripts and a few plain tools,
    so no real Swift, Python or Mac tool can run by accident."""
    folder.mkdir()
    real = shlex.quote(os.environ["PATH"])
    for tool in ("cat", "chmod", "cut", "date", "dirname", "head", "mkdir", "rm", "sed", "tr"):
        scripts[tool] = f'PATH={real} exec {tool} "$@"'
    for name, body in scripts.items():
        (folder / name).write_text(f"#!/bin/sh\n{body}\n", encoding="utf-8")
        (folder / name).chmod(0o755)
    return {"PATH": str(folder), "HOME": str(folder), "LOG": str(folder / "log")}


def mac(uname: str, silicon: bool, rosetta: bool = True) -> dict[str, str]:
    return {
        "uname": f'[ "$1" = -s ] && echo Darwin || echo {uname}',
        "sysctl": "echo 1" if silicon else "exit 1",
        "arch": "exit 0" if rosetta else "exit 1",
        "sw_vers": "echo 14.5",
    }


@needs_sh
@pytest.mark.parametrize(
    "this_mac, wanted, error",
    [
        (mac("x86_64", silicon=False), "", "Swift is missing"),  # Intel: accepted, gets as far as the compiler
        (mac("arm64", silicon=True), "", "Swift is missing"),
        (mac("arm64", silicon=True), "x86_64", "Swift is missing"),
        (mac("arm64", silicon=True, rosetta=False), "x86_64", "softwareupdate --install-rosetta"),
        (mac("x86_64", silicon=False), "arm64", "can only build the Intel app"),
        (mac("arm64", silicon=True), "i386", "FREEFALL_ARCH is arm64"),
    ],
)
def test_which_dmg_each_mac_can_build(tmp_path, this_mac, wanted, error):
    env = stand_ins(tmp_path / "bin", **this_mac)
    if wanted:
        env["FREEFALL_ARCH"] = wanted
    env.update(FREEFALL_DMG_WORK=str(tmp_path / "work"), FREEFALL_DMG_DIST=str(tmp_path / "dist"))
    out = subprocess.run(["/bin/sh", ROOT / "scripts/build_dmg.sh"], env=env, capture_output=True, text=True)
    assert out.returncode == 1 and error in out.stderr, out.stderr


@needs_sh
@pytest.mark.parametrize("arch, flags", [("", ""), ("x86_64", "--arch x86_64 ")])
def test_swift_builds_for_the_chip_asked_for(tmp_path, arch, flags):
    env = stand_ins(tmp_path / "bin", swift='echo "$@" >> "$LOG"; exit 1')
    if arch:
        env["FREEFALL_ARCH"] = arch
    subprocess.run(["/bin/sh", ROOT / "app/scripts/bundle.sh"], env=env, capture_output=True)
    assert (tmp_path / "bin/log").read_text(encoding="utf-8") == f"build -c release {flags}--product FreefallApp\n"


@needs_sh
@pytest.mark.parametrize("uv", [False, True])
@pytest.mark.parametrize("chip", ["x86_64", "arm64"])
def test_a_source_install_on_intel_takes_only_the_hash_lock(tmp_path, chip, uv):
    """pip would otherwise build cryptography from source, which needs Rust and OpenSSL 3."""
    root = tmp_path / "clone"
    (root / "scripts").mkdir(parents=True)
    shutil.copy(ROOT / "scripts/install.sh", root / "scripts/install.sh")
    python = f"""case "$*" in
  *platform.machine*) echo {chip} ;;
  "-m venv "*) mkdir -p "$3/bin" && cat "$0" > "$3/bin/python" && chmod 755 "$3/bin/python" ;;
  *"pip install"*) echo "pip $*" >> "$LOG" ;;
esac"""
    tools = {"python3.13": python}
    if uv:
        tools["uv"] = """case "$1" in
  venv) for last; do :; done; python3.13 -m venv "$last" ;;
  *) echo "uv $*" >> "$LOG" ;;
esac"""
    env = stand_ins(tmp_path / "bin", **mac(chip, chip == "arm64"), **tools)
    out = subprocess.run(["/bin/sh", root / "scripts/install.sh", "--brain"], env=env, capture_output=True, text=True)
    assert out.returncode == 0, out.stdout + out.stderr
    installs = [line for line in (tmp_path / "bin/log").read_text(encoding="utf-8").splitlines() if "install" in line]
    assert all(line.startswith("uv" if uv else "pip") for line in installs)
    if chip == "arm64":
        assert len(installs) == 1 and installs[0].endswith(f"-e {root}[local-stt]")
        return
    lock, brain = installs
    assert lock.endswith(f"--require-hashes --no-deps --only-binary :all: -r {root}/scripts/brain-lock.txt")
    assert brain.endswith(f"--no-deps --no-build-isolation -e {root}")
