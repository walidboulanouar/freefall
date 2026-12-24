#!/usr/bin/env bash
# Phone-only brain setup — run this INSIDE proot-distro's Ubuntu, not in Termux directly.
#
#   Termux:  pkg install proot-distro && proot-distro install ubuntu
#   Termux:  proot-distro login ubuntu
#   Ubuntu:  bash scripts/install-phone-brain.sh   (after cloning the repo, or paste this file)
#
# Or straight from the branch, before the repo exists:
#   curl -fsSL https://raw.githubusercontent.com/sanjanameena0710-arch/freefall-android-phone-/arena/0a2967f5-freefall-android-phone/scripts/install-phone-brain.sh -o setup.sh && bash setup.sh
#
# Android's own libraries (bionic) miss manylinux wheels, so pip would try to
# compile Rust crates (pydantic-core, cryptography) and often fail. Inside
# proot's Ubuntu everything is normal glibc Linux: wheels install as usual.
set -euo pipefail

REPO="https://github.com/sanjanameena0710-arch/freefall-android-phone-.git"
BRANCH="arena/0a2967f5-freefall-android-phone"
DIR="${FREEFALL_DIR:-$HOME/freefall-android-phone-}"

echo "==> [1/4] packages"
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq git python3 python3-venv python3-pip ca-certificates

echo "==> [2/4] python >= 3.11"
python3 - <<'PY'
import sys
if sys.version_info < (3, 11):
    raise SystemExit(
        f"Python {sys.version.split()[0]} mila, 3.11+ chahiye. "
        "proot-distro ka Ubuntu 24.04+ use karo (default ubuntu theek hai)."
    )
print("python", sys.version.split()[0], "ok")
PY

echo "==> [3/4] repo"
if [ -d "$DIR/.git" ]; then
    echo "repo pehle se maujood hai — clone skip"
else
    git clone --depth 1 --branch "$BRANCH" "$REPO" "$DIR"
fi
cd "$DIR"

echo "==> [4/4] venv + dependencies"
if [ ! -x .venv/bin/python ]; then
    python3 -m venv .venv
fi
.venv/bin/pip install -q --upgrade pip
.venv/bin/pip install -q -e .

if [ ! -f .env.phone ]; then
    cat > .env.phone <<'EOF'
# ===== Fireworks trial key yahan paste karo =====
export OPENAI_COMPATIBLE_API_KEY="fw_PASTE_YOUR_KEY_HERE"
export FREEFALL_OPENAI_COMPATIBLE_BASE_URL="https://api.fireworks.ai/inference/v1"
export FREEFALL_PROVIDER="openai-compatible:accounts/fireworks/models/glm-5p3-flash"
export FREEFALL_STT_LANGUAGE="hi"
export FREEFALL_DRIVE_ALLOWED="true"
EOF
fi

cat <<MSG

✅ Install complete!

Ab andar ke Ubuntu me ye 3 step:

  1) nano .env.phone          # key paste karo (Ctrl+O, Enter, Ctrl+X)
  2) source .env.phone
  3) .venv/bin/freefall serve --host 127.0.0.1 --port 8765

Phone app me URL daalo:  ws://127.0.0.1:8765/v1/session

Zaroori (alag Termux window me, proot ke bahar):
  termux-wake-lock            # phone sleep me brain ko na maare
  Termux ki battery optimization OFF karo.

Repo: $DIR
MSG
