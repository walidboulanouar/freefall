"""The local signing identity recovers when half of it is gone (public #2671).

Deleting ~/Library/Application Support/Freefall removed the signing keychain's
password file but not the keychain, and every `make app` after that stopped
with an error. app/scripts/local-identity.sh runs here with stand-ins for
`security` and `openssl` and a HOME under tmp_path: no real keychain, no key."""

import shutil
import subprocess
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "app" / "scripts" / "local-identity.sh"
if not SCRIPT.exists():
    pytest.skip("app/ not present", allow_module_level=True)
if sys.platform == "win32" or not shutil.which("sh"):
    pytest.skip("needs a POSIX sh (the script signs macOS builds)", allow_module_level=True)

# A keychain is one file: its password, then its certificate's SHA-1 once imported.
SECURITY = r"""#!/bin/sh
echo "$1" >> "$HOME/calls"
cmd="$1"; shift
for last in "$@"; do :; done
case "$cmd" in
  create-keychain) [ ! -e "$last" ] || { echo "already exists" >&2; exit 48; }
                   mkdir -p "$(dirname "$last")"; printf '%s\n' "$2" > "$last" ;;
  delete-keychain) rm "$last" ;;
  unlock-keychain) [ "$(head -n 1 "$last")" = "$2" ] || { echo "passphrase is not correct" >&2; exit 51; } ;;
  import)          echo "$NEW_SHA" >> "$3" ;;
  find-certificate) sha="$(sed -n 2p "$last")"; [ -n "$sha" ] || exit 44; echo "SHA-1 hash: $sha" ;;
esac
"""
OPENSSL = r"""#!/bin/sh
if [ "$1" = rand ]; then echo new-password; exit 0; fi
while [ $# -gt 0 ]; do
  case "$1" in -out|-keyout) : > "$2" ;; esac
  shift
done
"""
OLD_SHA, NEW_SHA = "A" * 40, "B" * 40


@pytest.fixture
def mac(tmp_path):
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir()
    for name, text in (("security", SECURITY), ("openssl", OPENSSL)):
        (bin_dir / name).write_text(text, encoding="utf-8")
        (bin_dir / name).chmod(0o755)
    home = tmp_path / "home"
    home.mkdir()
    return home


def keychain(home: Path) -> Path:
    return home / "Library" / "Keychains" / "freefall-signing.keychain-db"


def passfile(home: Path) -> Path:
    return home / "Library" / "Application Support" / "Freefall" / "signing-keychain.pass"


def write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


def run(home: Path) -> subprocess.CompletedProcess:
    env = {"PATH": f"{home.parent / 'bin'}:/usr/bin:/bin", "HOME": str(home), "NEW_SHA": NEW_SHA}
    return subprocess.run(["sh", str(SCRIPT)], env=env, capture_output=True, text=True, timeout=30)


def calls(home: Path) -> list[str]:
    return (home / "calls").read_text(encoding="utf-8").split()


def test_the_first_build_makes_an_identity_and_the_next_one_reuses_it(mac):
    first = run(mac)
    assert first.returncode == 0, first.stderr
    assert first.stdout == NEW_SHA + "\n"  # bundle.sh signs with exactly this line
    assert passfile(mac).stat().st_mode & 0o777 == 0o600
    (mac / "calls").unlink()
    again = run(mac)
    assert (again.returncode, again.stdout) == (0, NEW_SHA + "\n")
    assert calls(mac) == ["unlock-keychain", "find-certificate"]  # nothing made, nothing deleted


def test_a_deleted_password_file_gets_a_new_identity(mac):
    write(keychain(mac), f"old-password\n{OLD_SHA}\n")
    done = run(mac)
    assert done.returncode == 0, done.stderr
    assert done.stdout == NEW_SHA + "\n"
    assert "permissions once more" in done.stderr  # the new signature drops the old grants: say so
    assert run(mac).stdout == NEW_SHA + "\n"  # and the build after that is stable again


def test_a_first_run_that_stopped_before_the_certificate_starts_over(mac):
    write(keychain(mac), "old-password\n")
    write(passfile(mac), "old-password\n")
    done = run(mac)
    assert (done.returncode, done.stdout) == (0, NEW_SHA + "\n"), done.stderr


def test_a_password_that_does_not_fit_deletes_nothing_and_says_what_to_run(mac):
    write(keychain(mac), f"old-password\n{OLD_SHA}\n")
    write(passfile(mac), "another-password\n")
    done = run(mac)
    assert done.returncode == 1 and done.stdout == ""
    assert "make forget-signing" in done.stderr
    assert OLD_SHA in keychain(mac).read_text(encoding="utf-8")
    assert "delete-keychain" not in calls(mac)


def test_without_openssl_the_old_keychain_stays(mac, tmp_path):
    write(keychain(mac), f"old-password\n{OLD_SHA}\n")
    tools = tmp_path / "no-openssl"
    tools.mkdir()
    for name in ("awk", "cat", "sed", "head", "dirname", "mkdir", "rm", "mktemp"):
        (tools / name).symlink_to(shutil.which(name))
    (tools / "security").symlink_to(tmp_path / "bin" / "security")
    env = {"PATH": str(tools), "HOME": str(mac), "NEW_SHA": NEW_SHA}
    done = subprocess.run([shutil.which("sh"), str(SCRIPT)], env=env, capture_output=True, text=True, timeout=30)
    assert done.returncode == 1 and "openssl is needed" in done.stderr
    assert keychain(mac).exists()
